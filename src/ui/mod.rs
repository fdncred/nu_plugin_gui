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
pub mod theme_colors;
mod window;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::component::{Theme, ThemeMode, ThemeRegistry};
use gpui::{
    ActivationPolicy, AnyWindowHandle, App, AppContext, AsyncApp, Entity, Global, Hsla, QuitMode,
    SharedString, Task, TitlebarOptions, WeakEntity, WindowBounds, WindowOptions, px, size,
};

use crate::model::theme::ThemeChoice;
use crate::runtime::{CallRequest, Launch, UiMessage, WindowSettings};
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
            let theme = Theme::global(cx);
            cx.set_global(DefaultFonts {
                text: theme.font_family.clone(),
                mono: theme.mono_font_family.clone(),
            });
            cx.set_quit_mode(QuitMode::Explicit);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.set_activation_policy(ActivationPolicy::Accessory);
                }
            })
            .detach();
            let windows: Windows = Rc::default();
            cx.spawn(async move |cx| {
                open(*first, &platform, &windows, cx).await;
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
                    match message {
                        UiMessage::Launch(launch) => {
                            open(*launch, &platform, &windows, cx).await;
                        }
                        UiMessage::Close(token) => cx.update(|cx| close(token, &windows, cx)),
                        UiMessage::Term(..) => {}
                    }
                }
            })
            .detach();
        });
}

/// Open a window and keep it in `windows`. GPUI opens windows in a later
/// turn of its loop, so the message loop awaits this before it reads on: a
/// second launch can't take this one's terminal, and a close or terminal input
/// sent meanwhile finds the window.
async fn open(launch: Launch, platform: &HybridPlatform, windows: &Windows, cx: &mut AsyncApp) {
    let token = launch.token;
    let calls = launch.calls.clone();
    let opening = cx.update(|cx| start_opening(launch, platform, cx));
    let result = opening.await;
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
        }
        Err(err) => {
            let _ = calls.send(CallRequest::Failed(format!("{err:#}")));
        }
    }
}

/// Ask GPUI for the window `launch` describes.
fn start_opening(
    mut launch: Launch,
    platform: &HybridPlatform,
    cx: &mut App,
) -> Task<anyhow::Result<(AnyWindowHandle, Entity<GuiWindow>)>> {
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
        // Active before the window is ordered front. A window ordered front
        // while the app is still inactive may be what Stage Manager keeps
        // off stage, where macOS reports it hidden and GPUI draws it no
        // frames.
        cx.activate(true);
    } else if cx.windows().is_empty() {
        // The app starts with a Dock icon; a GUI drawn in the terminal
        // shouldn't put one there.
        cx.set_activation_policy(ActivationPolicy::Accessory);
    }
    apply_theme(&launch.settings, cx);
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
    gpui::open_window(options, cx, move |window, cx| {
        cx.new(|cx| GuiWindow::new(launch, in_terminal, window, cx))
    })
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

/// The fonts the theme came with, which a window without fonts of its own
/// goes back to. The theme is the app's, so another window may have
/// changed them.
struct DefaultFonts {
    text: SharedString,
    mono: SharedString,
}

impl Global for DefaultFonts {}

/// The monospace text of previews and logs, for a base font size: 13 at
/// the default 16, as gpui-component sets it, and in proportion otherwise.
fn mono_font_size(font_size: f32) -> f32 {
    font_size * 13.0 / 16.0
}

/// The background of a selected table row or list item: the window's
/// `background` with the theme's `blue` over it, stronger in a dark theme,
/// where the same share of blue shows less. gpui-component's own was a 20%
/// wash of pale blue in light and of dark blue in dark, too faint to find the
/// row by.
fn selected_row(background: Hsla, blue: Hsla, dark: bool) -> Hsla {
    background.blend(blue.opacity(if dark { 0.4 } else { 0.25 }))
}

/// A key as `gui bind` writes it, `normalize_chord`ed, read the way this
/// OS's windows match keys; `None` when it isn't a key.
pub fn parse_chord(chord: &str) -> Option<gpui::Keystroke> {
    let os = if cfg!(target_os = "macos") {
        gpui::OperatingSystem::Mac
    } else if cfg!(target_os = "windows") {
        gpui::OperatingSystem::Windows
    } else {
        gpui::OperatingSystem::Linux
    };
    gpui::Keystroke::parse_with_os(chord, os).ok()
}

/// Draw every window in the theme, font size, fonts and colors of
/// `settings`. The theme is the app's, so all open windows take them.
fn apply_theme(settings: &WindowSettings, cx: &mut App) {
    let mode = match settings.theme {
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::Dark => ThemeMode::Dark,
        ThemeChoice::System => ThemeMode::from(cx.window_appearance()),
    };
    Theme::change(mode, None, cx);
    // From the stock theme each time, so colors an earlier window set
    // don't stay once the config drops them.
    let registry = ThemeRegistry::global(cx);
    let stock = if mode.is_dark() {
        registry.default_dark_theme()
    } else {
        registry.default_light_theme()
    };
    let config = settings.colors.over(stock, mode);
    let (text, mono) = cx
        .try_global::<DefaultFonts>()
        .map(|fonts| (fonts.text.clone(), fonts.mono.clone()))
        .unwrap_or_default();
    let font_size = settings.font_size;
    Theme::update(cx, |theme| {
        theme.apply_config(&config);
        theme.font_size = px(font_size);
        theme.mono_font_size = px(mono_font_size(font_size));
        theme.font_family = settings.font.clone().map_or(text, SharedString::from);
        theme.mono_font_family = settings.mono_font.clone().map_or(mono, SharedString::from);
        let selected = selected_row(theme.background, theme.blue, mode.is_dark());
        if !settings.colors.sets("table.active.background", mode) {
            theme.table_active = selected;
        }
        if !settings.colors.sets("list.active.background", mode) {
            theme.list_active = selected;
        }
    });
}

#[cfg(test)]
mod tests {
    use gpui::{Hsla, rgb};

    use super::{mono_font_size, selected_row};

    #[test]
    fn monospace_text_follows_the_font_size() {
        assert_eq!(mono_font_size(16.0), 13.0, "gpui-component's own size");
        assert_eq!(mono_font_size(32.0), 26.0);
    }

    #[test]
    fn a_selected_row_stands_out_in_both_themes() {
        // gpui-component's default backgrounds and blues: white with
        // blue-600, and neutral-950 with blue-400.
        let themes = [(0xffffff, 0x2563eb, false), (0x0a0a0a, 0x60a5fa, true)];
        for (background, blue, dark) in themes {
            let background: Hsla = rgb(background).into();
            let selected = selected_row(background, rgb(blue).into(), dark);
            assert_eq!(selected.a, 1.0, "opaque, so rows under it don't show");
            assert!(
                (selected.l - background.l).abs() > 0.1,
                "dark: {dark}, {selected:?} is too close to {background:?}"
            );
        }
    }
}
