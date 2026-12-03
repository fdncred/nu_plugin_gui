//! The colors a builder's `--color` takes, checked when the GUI is built.

use serde::{Deserialize, Serialize};

/// A color a widget is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetColor {
    /// One of the theme's colors, which follows light and dark.
    Theme(ThemeColorName),
    /// A fixed color, `0xrrggbb`.
    Rgb(u32),
}

/// The theme colors a `--color` can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeColorName {
    Red,
    Green,
    Blue,
    Yellow,
    Magenta,
    Cyan,
    Primary,
    Danger,
    Success,
    Warning,
    Info,
    Muted,
    Foreground,
    White,
    Black,
}

impl WidgetColor {
    /// What `--color` takes, for its errors and help.
    pub const HELP: &'static str = "use red, green, blue, yellow, magenta, cyan, primary, danger, \
success, warning, info, muted, foreground, white, black, or '#rrggbb'";

    /// Read a color name or hex code, in any case.
    ///
    /// # Arguments
    ///
    /// * `text` - a name from [`WidgetColor::HELP`] (also purple, error,
    ///   gray, grey and default), or `#rgb` or `#rrggbb`
    ///
    /// # Returns
    ///
    /// The color, or `None` when `text` is neither.
    pub fn parse(text: &str) -> Option<Self> {
        let lower = text.trim().to_ascii_lowercase();
        if let Some(hex) = lower.strip_prefix('#') {
            let six = match hex.len() {
                3 => hex.chars().flat_map(|c| [c, c]).collect(),
                6 => hex.to_string(),
                _ => return None,
            };
            return u32::from_str_radix(&six, 16).ok().map(Self::Rgb);
        }
        Some(Self::Theme(match lower.as_str() {
            "red" => ThemeColorName::Red,
            "green" => ThemeColorName::Green,
            "blue" => ThemeColorName::Blue,
            "yellow" => ThemeColorName::Yellow,
            "magenta" | "purple" => ThemeColorName::Magenta,
            "cyan" => ThemeColorName::Cyan,
            "primary" => ThemeColorName::Primary,
            "danger" | "error" => ThemeColorName::Danger,
            "success" => ThemeColorName::Success,
            "warning" => ThemeColorName::Warning,
            "info" => ThemeColorName::Info,
            "muted" | "gray" | "grey" => ThemeColorName::Muted,
            "foreground" | "default" => ThemeColorName::Foreground,
            "white" => ThemeColorName::White,
            "black" => ThemeColorName::Black,
            _ => return None,
        }))
    }

    /// The color as `--color` writes it, for the inspector.
    pub fn name(self) -> String {
        match self {
            Self::Theme(name) => format!("{name:?}").to_lowercase(),
            Self::Rgb(n) => format!("#{n:06x}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_hex_codes_read_in_any_case() {
        assert_eq!(
            WidgetColor::parse(" Red "),
            Some(WidgetColor::Theme(ThemeColorName::Red))
        );
        assert_eq!(
            WidgetColor::parse("grey"),
            Some(WidgetColor::Theme(ThemeColorName::Muted))
        );
        assert_eq!(
            WidgetColor::parse("#A0b1C2"),
            Some(WidgetColor::Rgb(0xa0b1c2))
        );
        assert_eq!(WidgetColor::parse("#abc"), Some(WidgetColor::Rgb(0xaabbcc)));
    }

    #[test]
    fn anything_else_is_refused() {
        for text in ["", "redd", "#12", "#12345g", "rgb(1,2,3)"] {
            assert_eq!(WidgetColor::parse(text), None, "{text}");
        }
    }

    #[test]
    fn names_read_back() {
        assert_eq!(
            WidgetColor::parse("purple")
                .map(WidgetColor::name)
                .as_deref(),
            Some("magenta")
        );
        assert_eq!(WidgetColor::Rgb(0x0a0b0c).name(), "#0a0b0c");
    }
}
