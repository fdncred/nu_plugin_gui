//! The GUI definition and its runtime state, with no GPUI types.
//!
//! - [`app`]: the `gui` custom value builders pass along.
//! - [`widget`]: one widget per builder call.
//! - [`session`]: one window's state machine, driven by the GPUI view and
//!   by `gui debug`.
//! - [`hooks`]: what a hook's return value means.
//! - [`inspect`]: what the inspector shows about a widget, and the log of
//!   what happened in a window.
//! - [`theme`]: which theme a window draws in.
//! - [`color`]: the colors `--color` takes.
//! - [`saved`]: the settings picked in a window, kept for later ones.
//! - [`paint`]: styled text, from ANSI escapes ([`ansi`]), syntax
//!   highlighting ([`syntax`]), `LS_COLORS` ([`ls_colors`]) and
//!   `color_config` ([`type_colors`]).

pub mod ansi;
pub mod app;
pub mod color;
pub mod drive;
pub mod hooks;
pub mod inspect;
pub mod ls_colors;
pub mod markdown;
pub mod paint;
pub mod pickers;
pub mod saved;
pub mod session;
pub mod size;
pub mod syntax;
pub mod text;
pub mod theme;
pub mod tree;
pub mod type_colors;
pub mod widget;

pub use app::{Bind, GuiApp, gui_type};
pub use session::{Effect, Event, Session};
pub use widget::{Kind, Widget};
