//! Colors, sizes and other small look-and-feel decisions.

use gpui::component::Theme;
use gpui::{Hsla, rgb};

use crate::model::Session;
use crate::model::widget::Kind;

/// Window size when `gui run --size` isn't given: roomy for data, compact
/// for a form of controls.
pub fn default_size(session: &Session) -> (f32, f32) {
    let widgets = session.app.iter();
    if widgets
        .iter()
        .any(|w| w.kind.fills() && !w.kind.is_container())
    {
        return (1000.0, 680.0);
    }
    let controls = widgets.iter().filter(|w| !w.kind.is_container()).count() as f32;
    (560.0, (96.0 + 48.0 * controls).clamp(180.0, 720.0))
}

/// A color by name (red, green, ...) from the theme, or `#rrggbb`.
pub fn color(name: &str, theme: &Theme) -> Option<Hsla> {
    let lower = name.trim().to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix('#') {
        let hex = match hex.len() {
            3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
            6 => hex.to_string(),
            _ => return None,
        };
        return u32::from_str_radix(&hex, 16).ok().map(|n| rgb(n).into());
    }
    Some(match lower.as_str() {
        "red" => theme.red,
        "green" => theme.green,
        "blue" => theme.blue,
        "yellow" => theme.yellow,
        "magenta" | "purple" => theme.magenta,
        "cyan" => theme.cyan,
        "primary" => theme.primary,
        "danger" | "error" => theme.danger,
        "success" => theme.success,
        "warning" => theme.warning,
        "info" => theme.info,
        "muted" | "gray" | "grey" => theme.muted_foreground,
        "foreground" | "default" => theme.foreground,
        "white" => gpui::white(),
        "black" => gpui::black(),
        _ => return None,
    })
}

/// Whether a widget keeps its natural width inside a column instead of
/// stretching across it.
pub fn natural_width(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Button { .. }
            | Kind::Checkbox { .. }
            | Kind::Switch { .. }
            | Kind::Radio(_)
            | Kind::Label(_)
    )
}

/// Pixel width of a table column for its header and first cells.
pub fn column_width(header: &str, cells: &[&str], font_size: f32) -> f32 {
    let chars = cells
        .iter()
        .take(200)
        .map(|c| c.chars().count())
        .chain(std::iter::once(header.chars().count() + 2))
        .max()
        .unwrap_or(4);
    (chars as f32 * font_size * 0.6 + 24.0).clamp(56.0, 420.0)
}
