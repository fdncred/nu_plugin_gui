//! The GPUI side: one long-lived app on the main thread, one window per
//! `gui run`.
//!
//! The app starts when the first window is asked for, so a plugin process
//! that only builds `gui` values never shows up in the Dock. It then stays
//! up until Nushell stops the plugin: GPUI's quit on macOS ends the whole
//! process, which would kill the `gui run` call that is waiting for its
//! result. When the last window closes the app hides its Dock icon.
//!
//! A `gui run --term` window is drawn in the terminal instead (see
//! [`term`]): the app runs on [`HybridPlatform`], this OS's platform with
//! terminal windows added, and such a window never brings the Dock icon back.

mod controls;
mod platform;
mod style;
mod term;
mod window;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::component::{Theme, ThemeMode};
use gpui::{
    ActivationPolicy, AnyWindowHandle, App, AppContext, QuitMode, TitlebarOptions, WeakEntity,
    WindowBounds, WindowOptions, px, size,
};

use crate::runtime::{CallRequest, Launch, ThemeChoice, UiMessage};
use platform::HybridPlatform;
use term::TermWindowConfig;
use window::GuiWindow;

/// An open window.
struct Entry {
    handle: AnyWindowHandle,
    view: WeakEntity<GuiWindow>,
    /// The terminal it is drawn in, for `--term`. Weak, so a closed window's
    /// renderer goes with it.
    term: Option<Weak<term::Inner>>,
}

/// Open windows by `gui run` token, so Ctrl-C in the shell can close one.
type Windows = Rc<RefCell<HashMap<u64, Entry>>>;

/// Run the GUI loop on the calling (main) thread. Returns only if every
/// sender is gone before the first window is asked for.
pub fn run(mut rx: UnboundedReceiver<UiMessage>) {
    let first = loop {
        match futures::executor::block_on(rx.next()) {
            Some(UiMessage::Launch(launch)) => break launch,
            Some(UiMessage::Close(_) | UiMessage::Term(..)) => continue,
            None => return,
        }
    };
    let platform = HybridPlatform::new();
    // The components draw their check marks, chevrons and close buttons
    // from gpui-kit's bundled icons.
    let assets = gpui::assets::Assets::new("");
    gpui::Application::with_platform(platform.clone())
        .with_assets(assets)
        .run(move |cx: &mut App| {
            gpui::init(cx);
            cx.set_quit_mode(QuitMode::Explicit);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.set_activation_policy(ActivationPolicy::Accessory);
                }
            })
            .detach();
            let windows: Windows = Rc::default();
            open(*first, &platform, &windows, cx);
            cx.spawn(async move |cx| {
                while let Some(message) = rx.next().await {
                    if let UiMessage::Term(token, message) = message {
                        // Terminal input goes to the window the way a
                        // platform sends it: with no GPUI update running.
                        let term = windows
                            .borrow()
                            .get(&token)
                            .and_then(|entry| entry.term.as_ref())
                            .and_then(Weak::upgrade);
                        if let Some(term) = term {
                            term.handle(message);
                        }
                        continue;
                    }
                    cx.update(|cx| match message {
                        UiMessage::Launch(launch) => open(*launch, &platform, &windows, cx),
                        UiMessage::Close(token) => close(token, &windows, cx),
                        UiMessage::Term(..) => {}
                    });
                }
            })
            .detach();
        });
}

fn open(mut launch: Launch, platform: &HybridPlatform, windows: &Windows, cx: &mut App) {
    let token = launch.token;
    let calls = launch.calls.clone();
    let term = match launch.term.take() {
        Some(term) => match term::offscreen_renderer() {
            Ok(renderer) => Some(TermWindowConfig {
                view: term.view,
                output: term.output,
                renderer,
                calls: calls.clone(),
            }),
            Err(_) => {
                // No GPU to draw with: give the terminal back and open a
                // window, as when the terminal can't show images.
                let _ = calls.send(CallRequest::LeaveTerminal);
                None
            }
        },
        None => None,
    };
    let in_terminal = term.is_some();
    if !in_terminal {
        cx.set_activation_policy(ActivationPolicy::Regular);
    } else if cx.windows().is_empty() {
        // The app starts with a Dock icon; a GUI drawn in the terminal
        // shouldn't put one there.
        cx.set_activation_policy(ActivationPolicy::Accessory);
    }
    apply_theme(launch.settings.theme, launch.settings.font_size, cx);
    let (width, height) = match &term {
        Some(term) => term.view.logical_size(),
        None => launch
            .settings
            .size
            .unwrap_or_else(|| style::default_size(&launch.session)),
    };
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(launch.settings.title.clone().into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::centered(
            None,
            size(px(width), px(height)),
            cx,
        )),
        window_min_size: (!in_terminal).then(|| size(px(320.), px(160.))),
        ..Default::default()
    };
    if let Some(term) = term {
        platform.next_window_in_terminal(term);
    }
    let result = gpui::open_window(options, cx, |window, cx| {
        cx.new(|cx| GuiWindow::new(launch, window, cx))
    });
    let term = platform.take_opened();
    match result {
        Ok((handle, view)) => {
            windows.borrow_mut().insert(
                token,
                Entry {
                    handle,
                    view: view.downgrade(),
                    term,
                },
            );
            if !in_terminal {
                cx.activate(true);
            }
        }
        Err(err) => {
            let _ = calls.send(CallRequest::Failed(format!("{err:#}")));
        }
    }
}

fn close(token: u64, windows: &Windows, cx: &mut App) {
    let Some(entry) = windows.borrow_mut().remove(&token) else {
        return;
    };
    let _ = entry.view.update(cx, |view, _| view.close_from_shell());
    let _ = entry
        .handle
        .update(cx, |_, window, _| window.remove_window());
}

fn apply_theme(choice: ThemeChoice, font_size: f32, cx: &mut App) {
    let mode = match choice {
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::Dark => ThemeMode::Dark,
        ThemeChoice::System => ThemeMode::from(cx.window_appearance()),
    };
    Theme::change(mode, None, cx);
    Theme::update(cx, |theme| {
        theme.font_size = px(font_size);
    });
}
