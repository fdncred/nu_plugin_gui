//! The GPUI side of `gui run --term`: a platform window whose surface is the
//! terminal. Modeled on fffinder's terminal window.
//!
//! GPUI lays the window out and paints it as it would a native one. When it
//! wants a frame it calls [`PlatformWindow::draw`], which renders the scene
//! offscreen (Metal on macOS, wgpu on Linux and Windows) and sends the pixels
//! to the terminal's writer thread. GPUI asks for frames only when something
//! changed, at most every [`FRAME_INTERVAL`]. Terminal input comes in through
//! [`Inner::handle`] and reaches GPUI as the events a native window sends.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use futures::channel::oneshot;
use gpui::{
    BackgroundExecutor, Bounds, Capslock, CursorStyle, DevicePixels, DispatchEventResult,
    ForegroundExecutor, GpuSpecs, KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, PlatformAtlas, PlatformDisplay, PlatformHeadlessRenderer,
    PlatformInput, PlatformInputHandler, PlatformWindow, Point, PromptButton, PromptLevel,
    RequestFrameOptions, Scene, ScrollDelta, ScrollEvent, ScrollSource, Size, TouchPhase,
    WindowAppearance, WindowBackgroundAppearance, WindowBounds, WindowControlArea,
    WindowVisibility, point, px, size,
};

use crate::runtime::CallRequest;
use crate::term::input::{Button, Mods, MouseKind, TermEvent};
use crate::term::{Frame, Output, TermMessage, View};

/// Frames are drawn at most this often, about 60 a second.
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

/// Lines one wheel notch scrolls. A terminal reports each notch alone.
const WHEEL_LINES: f32 = 3.0;

/// Two presses closer than this count as a double-click.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// What a terminal window needs from the `gui run` that opens it.
pub struct TermWindowConfig {
    pub view: View,
    pub output: mpsc::Sender<Output>,
    pub renderer: Box<dyn PlatformHeadlessRenderer>,
    /// Back to the `gui run` call, to report a window that can't draw.
    pub calls: mpsc::Sender<CallRequest>,
}

/// The renderer that draws terminal frames offscreen.
///
/// # Errors
///
/// Fails when the GPU can't be used, for example in a session without one.
pub fn offscreen_renderer() -> anyhow::Result<Box<dyn PlatformHeadlessRenderer>> {
    #[cfg(windows)]
    {
        // GPUI has no offscreen renderer of its own on Windows.
        Ok(Box::new(gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?))
    }
    #[cfg(not(windows))]
    {
        gpui::platform::current_headless_renderer()?
            .ok_or_else(|| anyhow::anyhow!("GPUI has no offscreen renderer on this platform"))
    }
}

/// GPUI owns the window; the UI thread keeps a weak handle to feed it input.
pub struct TerminalWindow(Rc<Inner>);

pub struct Inner {
    state: RefCell<State>,
    callbacks: RefCell<Callbacks>,
    renderer: RefCell<Box<dyn PlatformHeadlessRenderer>>,
    atlas: Arc<dyn PlatformAtlas>,
    output: mpsc::Sender<Output>,
    calls: mpsc::Sender<CallRequest>,
    foreground: ForegroundExecutor,
    background: BackgroundExecutor,
    display: Option<Rc<dyn PlatformDisplay>>,
    appearance: WindowAppearance,
    frame_scheduled: Cell<bool>,
    last_frame: Cell<Option<Instant>>,
    last_checksum: Cell<Option<u64>>,
    cursor: Cell<Option<CursorStyle>>,
    failed: Cell<bool>,
}

struct State {
    view: View,
    input_handler: Option<PlatformInputHandler>,
    title: String,
    active: bool,
    mouse: Point<Pixels>,
    modifiers: Modifiers,
    held: Option<MouseButton>,
    last_press: Option<(Instant, MouseButton, Point<Pixels>, usize)>,
}

type ResizeCallback = Box<dyn FnMut(Size<Pixels>, f32)>;

/// GPUI's callbacks. Each is taken out while it runs, since it may call back
/// into the window.
#[derive(Default)]
struct Callbacks {
    request_frame: Option<Box<dyn FnMut(RequestFrameOptions)>>,
    input: Option<Box<dyn FnMut(PlatformInput) -> DispatchEventResult>>,
    active_status: Option<Box<dyn FnMut(bool)>>,
    resize: Option<ResizeCallback>,
    close: Option<Box<dyn FnOnce()>>,
}

impl TerminalWindow {
    pub fn new(
        config: TermWindowConfig,
        foreground: ForegroundExecutor,
        background: BackgroundExecutor,
        display: Option<Rc<dyn PlatformDisplay>>,
        appearance: WindowAppearance,
    ) -> TerminalWindow {
        let TermWindowConfig {
            view,
            output,
            renderer,
            calls,
        } = config;
        let inner = Rc::new(Inner {
            state: RefCell::new(State {
                view,
                input_handler: None,
                title: String::new(),
                active: true,
                mouse: Point::default(),
                modifiers: Modifiers::default(),
                held: None,
                last_press: None,
            }),
            callbacks: RefCell::default(),
            atlas: renderer.sprite_atlas(),
            renderer: RefCell::new(renderer),
            output,
            calls,
            foreground,
            background,
            display,
            appearance,
            frame_scheduled: Cell::new(false),
            last_frame: Cell::new(None),
            last_checksum: Cell::new(None),
            cursor: Cell::new(None),
            failed: Cell::new(false),
        });
        inner.schedule_frame();
        TerminalWindow(inner)
    }

    pub fn handle(&self) -> Weak<Inner> {
        Rc::downgrade(&self.0)
    }
}

impl Inner {
    /// Terminal input or a resize, from the reader thread by way of the UI
    /// thread. Must run with no GPUI update in progress: the input callback
    /// updates the window.
    pub fn handle(self: &Rc<Self>, message: TermMessage) {
        match message {
            TermMessage::Event(TermEvent::Key(key)) => {
                let keystroke = Keystroke {
                    modifiers: modifiers(key.mods),
                    key: key.name,
                    key_char: key.text.clone(),
                };
                self.state.borrow_mut().modifiers = keystroke.modifiers;
                let unhandled = self.dispatch(PlatformInput::KeyDown(KeyDownEvent {
                    keystroke,
                    is_held: false,
                    prefer_character_input: false,
                }));
                // A key nothing bound types its text, as a native window's
                // input method would.
                if unhandled && let Some(text) = key.text {
                    self.insert_text(&text);
                }
            }
            TermMessage::Event(TermEvent::Mouse(mouse)) => {
                let position = self.position(mouse.x, mouse.y);
                let modifiers = modifiers(mouse.mods);
                for input in self.mouse_input(mouse.kind, position, modifiers) {
                    self.dispatch(input);
                }
            }
            TermMessage::Event(TermEvent::Paste(text)) => self.insert_text(&text),
            TermMessage::Event(TermEvent::Focus(active)) => {
                self.state.borrow_mut().active = active;
                let callback = self.callbacks.borrow_mut().active_status.take();
                if let Some(mut callback) = callback {
                    callback(active);
                    self.callbacks.borrow_mut().active_status = Some(callback);
                }
            }
            // The reader turns Ctrl-C into closing the window.
            TermMessage::Event(TermEvent::Interrupt) => {}
            TermMessage::Resize(view) => {
                self.state.borrow_mut().view = view;
                let (width, height) = view.logical_size();
                let callback = self.callbacks.borrow_mut().resize.take();
                if let Some(mut callback) = callback {
                    callback(size(px(width), px(height)), view.scale());
                    self.callbacks.borrow_mut().resize = Some(callback);
                }
                self.schedule_frame();
            }
        }
    }

    /// The GPUI events for a terminal mouse report.
    fn mouse_input(
        &self,
        kind: MouseKind,
        position: Point<Pixels>,
        modifiers: Modifiers,
    ) -> Vec<PlatformInput> {
        let mut state = self.state.borrow_mut();
        let moved = state.mouse != position;
        state.mouse = position;
        state.modifiers = modifiers;
        let mut inputs = Vec::new();
        match kind {
            MouseKind::Press(button) => {
                let button = mouse_button(button);
                // A press can come without a move to its spot first; hover
                // state would be stale without one.
                if moved {
                    inputs.push(PlatformInput::MouseMove(MouseMoveEvent {
                        position,
                        pressed_button: None,
                        modifiers,
                    }));
                }
                let now = Instant::now();
                let click_count = match state.last_press {
                    Some((at, last, near, count))
                        if last == button
                            && now.duration_since(at) < DOUBLE_CLICK
                            && (near.x - position.x).abs() < px(8.)
                            && (near.y - position.y).abs() < px(8.) =>
                    {
                        count + 1
                    }
                    _ => 1,
                };
                state.last_press = Some((now, button, position, click_count));
                state.held = Some(button);
                inputs.push(PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                    first_mouse: false,
                }));
            }
            MouseKind::Release(button) => {
                let button = state.held.take().unwrap_or(mouse_button(button));
                let click_count = state.last_press.map(|(.., count)| count).unwrap_or(1);
                inputs.push(PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position,
                    modifiers,
                    click_count,
                }));
            }
            MouseKind::Move(button) => {
                inputs.push(PlatformInput::MouseMove(MouseMoveEvent {
                    position,
                    pressed_button: button.map(mouse_button).or(state.held),
                    modifiers,
                }));
            }
            MouseKind::Scroll { dx, dy } => {
                inputs.push(PlatformInput::Scroll(ScrollEvent {
                    position,
                    delta: ScrollDelta::Lines(point(
                        -f32::from(dx) * WHEEL_LINES,
                        -f32::from(dy) * WHEEL_LINES,
                    )),
                    modifiers,
                    touch_phase: TouchPhase::Moved,
                    source: ScrollSource::Pointer,
                }));
            }
        }
        inputs
    }

    /// A mouse report's place in window coordinates.
    fn position(&self, x: u32, y: u32) -> Point<Pixels> {
        let view = self.state.borrow().view;
        position(&view, x, y)
    }

    /// Hand an event to GPUI. True when nothing claimed it.
    fn dispatch(&self, input: PlatformInput) -> bool {
        let callback = self.callbacks.borrow_mut().input.take();
        let Some(mut callback) = callback else {
            return true;
        };
        let result = callback(input);
        self.callbacks.borrow_mut().input = Some(callback);
        result.propagate
    }

    /// Type into the focused text field, if there is one.
    fn insert_text(&self, text: &str) {
        let handler = self.state.borrow_mut().input_handler.take();
        if let Some(mut handler) = handler {
            handler.replace_text_in_range(None, text);
            self.state.borrow_mut().input_handler = Some(handler);
        }
    }

    /// Show `style` as the terminal's mouse pointer (OSC 22).
    pub fn set_pointer(&self, style: CursorStyle) {
        if self.cursor.replace(Some(style)) != Some(style) {
            let _ = self.output.send(Output::Codes(format!(
                "\x1b]22;{}\x1b\\",
                pointer_name(style)
            )));
        }
    }

    /// Ask GPUI for a frame soon, unless one is already on the way. GPUI
    /// draws only when something changed, so asking costs little.
    fn schedule_frame(self: &Rc<Self>) {
        if self.failed.get() || self.frame_scheduled.replace(true) {
            return;
        }
        let wait = self.last_frame.get().map_or(Duration::ZERO, |at| {
            FRAME_INTERVAL.saturating_sub(at.elapsed())
        });
        let timer = (!wait.is_zero()).then(|| self.background.timer(wait));
        let weak = Rc::downgrade(self);
        self.foreground
            .spawn(async move {
                if let Some(timer) = timer {
                    timer.await;
                }
                if let Some(inner) = weak.upgrade() {
                    inner.frame_scheduled.set(false);
                    inner.request_frame();
                }
            })
            .detach();
    }

    fn request_frame(&self) {
        self.last_frame.set(Some(Instant::now()));
        let callback = self.callbacks.borrow_mut().request_frame.take();
        if let Some(mut callback) = callback {
            callback(RequestFrameOptions::default());
            self.callbacks.borrow_mut().request_frame = Some(callback);
        }
    }

    /// The window can't draw: report it to `gui run`, which fails with the
    /// message and gives the terminal back, and close the window.
    fn fail(self: &Rc<Self>, message: String) {
        if self.failed.replace(true) {
            return;
        }
        let _ = self.calls.send(CallRequest::Failed(format!(
            "couldn't draw the GUI for the terminal: {message}"
        )));
        let weak = Rc::downgrade(self);
        // Closing removes the window, which mustn't happen inside its draw.
        self.foreground
            .spawn(async move {
                let close = weak
                    .upgrade()
                    .and_then(|inner| inner.callbacks.borrow_mut().close.take());
                if let Some(close) = close {
                    close();
                }
            })
            .detach();
    }

    fn render(&self, scene: &Scene) -> anyhow::Result<image::RgbaImage> {
        let (width, height) = self.state.borrow().view.pixels();
        let device = size(DevicePixels(width as i32), DevicePixels(height as i32));
        self.renderer
            .borrow_mut()
            .render_scene_to_image(scene, device)
    }
}

/// A mouse report's place in window coordinates: the pixel it names, or the
/// middle of its cell.
fn position(view: &View, x: u32, y: u32) -> Point<Pixels> {
    let (width, height) = view.pixels();
    let (x, y) = if view.pixel_mouse {
        (
            x.min(width.saturating_sub(1)) as f32,
            y.min(height.saturating_sub(1)) as f32,
        )
    } else {
        let (cell_w, cell_h) = view.cell;
        (
            (x.min(view.columns.saturating_sub(1)) as f32 + 0.5) * cell_w as f32,
            (y.min(view.rows.saturating_sub(1)) as f32 + 0.5) * cell_h as f32,
        )
    };
    let scale = view.scale();
    point(px(x / scale), px(y / scale))
}

fn modifiers(mods: Mods) -> Modifiers {
    Modifiers {
        control: mods.ctrl,
        alt: mods.alt,
        shift: mods.shift,
        platform: mods.platform,
        ..Modifiers::default()
    }
}

fn mouse_button(button: Button) -> MouseButton {
    match button {
        Button::Left => MouseButton::Left,
        Button::Middle => MouseButton::Middle,
        Button::Right => MouseButton::Right,
    }
}

/// The CSS cursor name for a pointer shape, which terminals take in OSC 22.
fn pointer_name(style: CursorStyle) -> &'static str {
    match style {
        CursorStyle::IBeam => "text",
        CursorStyle::Crosshair => "crosshair",
        CursorStyle::ClosedHand => "grabbing",
        CursorStyle::OpenHand => "grab",
        CursorStyle::PointingHand => "pointer",
        CursorStyle::ResizeLeft => "w-resize",
        CursorStyle::ResizeRight => "e-resize",
        CursorStyle::ResizeLeftRight => "ew-resize",
        CursorStyle::ResizeUp => "n-resize",
        CursorStyle::ResizeDown => "s-resize",
        CursorStyle::ResizeUpDown => "ns-resize",
        CursorStyle::ResizeUpLeftDownRight => "nwse-resize",
        CursorStyle::ResizeUpRightDownLeft => "nesw-resize",
        CursorStyle::ResizeColumn => "col-resize",
        CursorStyle::ResizeRow => "row-resize",
        CursorStyle::IBeamCursorForVerticalLayout => "vertical-text",
        CursorStyle::OperationNotAllowed => "not-allowed",
        CursorStyle::DragLink => "alias",
        CursorStyle::DragCopy => "copy",
        CursorStyle::ContextualMenu => "context-menu",
        _ => "default",
    }
}

/// A fast fingerprint of a frame's pixels, to skip sending repeats.
fn checksum(bytes: &[u8]) -> u64 {
    let (words, rest) = bytes.as_chunks::<8>();
    let mut hash = 0x9e37_79b9_7f4a_7c15u64 ^ bytes.len() as u64;
    for word in words {
        hash = (hash ^ u64::from_le_bytes(*word)).wrapping_mul(0x0100_0000_01b3);
        hash ^= hash >> 29;
    }
    for byte in rest {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

impl raw_window_handle::HasWindowHandle for TerminalWindow {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::NotSupported)
    }
}

impl raw_window_handle::HasDisplayHandle for TerminalWindow {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::NotSupported)
    }
}

impl PlatformWindow for TerminalWindow {
    fn bounds(&self) -> Bounds<Pixels> {
        Bounds::new(Point::default(), self.content_size())
    }

    fn is_maximized(&self) -> bool {
        true
    }

    fn window_bounds(&self) -> WindowBounds {
        WindowBounds::Windowed(self.bounds())
    }

    fn content_size(&self) -> Size<Pixels> {
        let (width, height) = self.0.state.borrow().view.logical_size();
        size(px(width), px(height))
    }

    /// The terminal decides the size.
    fn resize(&mut self, _size: Size<Pixels>) {}

    fn scale_factor(&self) -> f32 {
        self.0.state.borrow().view.scale()
    }

    fn appearance(&self) -> WindowAppearance {
        self.0.appearance
    }

    fn display(&self) -> Option<Rc<dyn PlatformDisplay>> {
        self.0.display.clone()
    }

    fn mouse_position(&self) -> Point<Pixels> {
        self.0.state.borrow().mouse
    }

    fn modifiers(&self) -> Modifiers {
        self.0.state.borrow().modifiers
    }

    fn capslock(&self) -> Capslock {
        Capslock::default()
    }

    fn set_input_handler(&mut self, input_handler: PlatformInputHandler) {
        self.0.state.borrow_mut().input_handler = Some(input_handler);
    }

    fn take_input_handler(&mut self) -> Option<PlatformInputHandler> {
        self.0.state.borrow_mut().input_handler.take()
    }

    /// GPUI draws its own prompts when the platform has none.
    fn prompt(
        &self,
        _level: PromptLevel,
        _msg: &str,
        _detail: Option<&str>,
        _answers: &[PromptButton],
    ) -> Option<oneshot::Receiver<usize>> {
        None
    }

    fn activate(&self) {}

    fn is_active(&self) -> bool {
        self.0.state.borrow().active
    }

    fn visibility(&self) -> WindowVisibility {
        WindowVisibility::Visible
    }

    fn is_hovered(&self) -> bool {
        true
    }

    fn background_appearance(&self) -> WindowBackgroundAppearance {
        WindowBackgroundAppearance::Opaque
    }

    /// The title stays with the window; the terminal's tab keeps its own.
    fn set_title(&mut self, title: &str) {
        self.0.state.borrow_mut().title = title.to_string();
    }

    fn get_title(&self) -> String {
        self.0.state.borrow().title.clone()
    }

    fn set_background_appearance(&self, _background_appearance: WindowBackgroundAppearance) {}

    fn minimize(&self) {}

    fn zoom(&self) {}

    fn toggle_fullscreen(&self) {}

    fn is_fullscreen(&self) -> bool {
        false
    }

    fn frame_waker(&self) -> Option<Rc<dyn Fn()>> {
        let weak = Rc::downgrade(&self.0);
        Some(Rc::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.schedule_frame();
            }
        }))
    }

    fn on_request_frame(&self, callback: Box<dyn FnMut(RequestFrameOptions)>) {
        self.0.callbacks.borrow_mut().request_frame = Some(callback);
    }

    fn schedule_frame(&self) {
        self.0.schedule_frame();
    }

    fn on_input(&self, callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>) {
        self.0.callbacks.borrow_mut().input = Some(callback);
    }

    fn on_active_status_change(&self, callback: Box<dyn FnMut(bool)>) {
        self.0.callbacks.borrow_mut().active_status = Some(callback);
    }

    fn on_visibility_change(&self, _callback: Box<dyn FnMut(WindowVisibility)>) {}

    fn on_hover_status_change(&self, _callback: Box<dyn FnMut(bool)>) {}

    fn on_resize(&self, callback: Box<dyn FnMut(Size<Pixels>, f32)>) {
        self.0.callbacks.borrow_mut().resize = Some(callback);
    }

    fn on_moved(&self, _callback: Box<dyn FnMut()>) {}

    fn on_display_changed(&self, _callback: Box<dyn FnMut()>) {}

    fn on_should_close(&self, _callback: Box<dyn FnMut() -> bool>) {}

    fn on_hit_test_window_control(&self, _callback: Box<dyn FnMut() -> Option<WindowControlArea>>) {
    }

    fn on_close(&self, callback: Box<dyn FnOnce()>) {
        self.0.callbacks.borrow_mut().close = Some(callback);
    }

    fn on_appearance_changed(&self, _callback: Box<dyn FnMut()>) {}

    fn draw(&self, scene: &Scene) {
        if self.0.failed.get() {
            return;
        }
        match self.0.render(scene) {
            Ok(image) => {
                let (width, height) = image.dimensions();
                let rgba = image.into_raw();
                let sum = checksum(&rgba) ^ (u64::from(width) << 32 | u64::from(height));
                if self.0.last_checksum.replace(Some(sum)) == Some(sum) {
                    return;
                }
                let view = self.0.state.borrow().view;
                let _ = self.0.output.send(Output::Frame(Frame {
                    rgba,
                    width,
                    height,
                    view,
                }));
            }
            Err(err) => self.0.fail(format!("{err:#}")),
        }
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.0.atlas.clone()
    }

    fn is_subpixel_rendering_supported(&self) -> bool {
        false
    }

    fn gpu_specs(&self) -> Option<GpuSpecs> {
        None
    }

    fn update_ime_position(&self, _bounds: Bounds<Pixels>) {}

    /// `gui run --snapshot` works in the terminal too.
    fn render_to_image(&self, scene: &Scene) -> anyhow::Result<image::RgbaImage> {
        self.0.render(scene)
    }

    /// The terminal's window isn't this process's.
    #[cfg(windows)]
    fn get_raw_handle(&self) -> ::windows::Win32::Foundation::HWND {
        ::windows::Win32::Foundation::HWND::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(pixel_mouse: bool) -> View {
        View {
            columns: 10,
            rows: 4,
            cell: (8, 16),
            pixel_mouse,
        }
    }

    #[test]
    fn cells_map_to_their_middles() {
        let view = view(false);
        assert_eq!(position(&view, 0, 0), point(px(4.), px(8.)));
        assert_eq!(position(&view, 9, 3), point(px(76.), px(56.)));
        // Past the edge clamps to the last cell.
        assert_eq!(position(&view, 50, 50), point(px(76.), px(56.)));
    }

    #[test]
    fn pixels_map_through_the_scale() {
        let mut view = view(true);
        assert_eq!(position(&view, 10, 20), point(px(10.), px(20.)));
        // Tall cells mean a 2× display: two terminal pixels per point.
        view.cell = (16, 32);
        assert_eq!(position(&view, 10, 20), point(px(5.), px(10.)));
    }

    #[test]
    fn checksums_tell_frames_apart() {
        assert_ne!(checksum(&[0; 64]), checksum(&[1; 64]));
        assert_eq!(checksum(&[7; 65]), checksum(&[7; 65]));
    }

    #[test]
    fn every_pointer_shape_has_a_css_name() {
        assert_eq!(pointer_name(CursorStyle::Arrow), "default");
        assert_eq!(pointer_name(CursorStyle::PointingHand), "pointer");
        assert_eq!(pointer_name(CursorStyle::IBeam), "text");
    }
}
