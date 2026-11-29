//! Which theme a window draws in, as `gui run --theme`,
//! `$env.config.plugins.gui.theme` and a hook's `theme` field name it.

use serde::{Deserialize, Serialize};

/// Light, dark, or the system's appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    Light,
    Dark,
    /// Follow the OS appearance.
    System,
}

impl ThemeChoice {
    /// A theme by name, in any case: `light`, `dark`, or `system` (also
    /// `auto`).
    ///
    /// # Returns
    ///
    /// The theme, or `None` for any other name.
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "system" | "auto" => Some(Self::System),
            _ => None,
        }
    }

    /// The name [`ThemeChoice::parse`] reads back.
    pub fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ThemeChoice;

    #[test]
    fn names_read_back_in_any_case() {
        for theme in [ThemeChoice::Light, ThemeChoice::Dark, ThemeChoice::System] {
            assert_eq!(ThemeChoice::parse(theme.name()), Some(theme));
        }
        assert_eq!(ThemeChoice::parse("DARK"), Some(ThemeChoice::Dark));
        assert_eq!(ThemeChoice::parse("auto"), Some(ThemeChoice::System));
        assert_eq!(ThemeChoice::parse("blue"), None);
    }
}
