//! `$env.config.plugins.gui.colors`: single theme colors set over the light
//! and dark themes, by the names gpui-component's theme files use
//! (`background`, `primary.background`, `table.active.background`, ...).
//!
//! A nested record spells a dotted name, so `{primary: {background: ...}}`
//! is `primary.background`. Colors under `light` or `dark` apply to that
//! theme alone, over those for both.

use std::rc::Rc;

use gpui::component::{ThemeConfig, ThemeConfigColors, ThemeMode, try_parse_color};
use nu_protocol::{Record, Span, Value};
use serde_json::{Map, Value as Json};

/// The colors set for both themes and for each one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThemeColors {
    both: Map<String, Json>,
    light: Map<String, Json>,
    dark: Map<String, Json>,
}

/// A `colors` setting that can't be used, with where it went wrong.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ThemeColorsError {
    #[error("use a record of theme colors")]
    NotARecord { span: Span },
    #[error("{name} isn't a theme color")]
    UnknownName { name: String, span: Span },
    #[error("{name} needs a color such as '#1e66f5' or 'blue-500'")]
    NotAColor { name: String, span: Span },
}

impl ThemeColorsError {
    /// Where in the config the setting is.
    pub fn span(&self) -> Span {
        match self {
            Self::NotARecord { span }
            | Self::UnknownName { span, .. }
            | Self::NotAColor { span, .. } => *span,
        }
    }
}

impl ThemeColors {
    /// Read the setting.
    ///
    /// # Arguments
    ///
    /// * `value` - `$env.config.plugins.gui.colors`
    ///
    /// # Errors
    ///
    /// When it isn't a record, names something that isn't a theme color, or
    /// gives one a value gpui-component can't read as a color.
    pub fn from_value(value: &Value) -> Result<Self, ThemeColorsError> {
        let record = value
            .as_record()
            .map_err(|_| ThemeColorsError::NotARecord { span: value.span() })?;
        let known = known_names();
        let mut out = Self::default();
        for (key, v) in record.iter() {
            let side = match key.as_str() {
                "light" => &mut out.light,
                "dark" => &mut out.dark,
                _ => {
                    collect(key, v, &known, &mut out.both)?;
                    continue;
                }
            };
            let inner = v
                .as_record()
                .map_err(|_| ThemeColorsError::NotARecord { span: v.span() })?;
            for (k, v) in inner.iter() {
                collect(k, v, &known, side)?;
            }
        }
        Ok(out)
    }

    /// Whether `name` is set for the theme in `mode`, so the window keeps it.
    pub fn sets(&self, name: &str, mode: ThemeMode) -> bool {
        self.both.contains_key(name) || self.side(mode).contains_key(name)
    }

    /// `base` with these colors in place of its own; `base` itself when
    /// none are set.
    pub fn over(&self, base: &Rc<ThemeConfig>, mode: ThemeMode) -> Rc<ThemeConfig> {
        let side = self.side(mode);
        if self.both.is_empty() && side.is_empty() {
            return base.clone();
        }
        let Ok(Json::Object(mut colors)) = serde_json::to_value(&base.colors) else {
            return base.clone();
        };
        colors.extend(self.both.clone());
        colors.extend(side.clone());
        let Ok(colors) = serde_json::from_value::<ThemeConfigColors>(Json::Object(colors)) else {
            return base.clone();
        };
        let mut config = (**base).clone();
        config.colors = colors;
        Rc::new(config)
    }

    fn side(&self, mode: ThemeMode) -> &Map<String, Json> {
        if mode.is_dark() {
            &self.dark
        } else {
            &self.light
        }
    }
}

/// The theme color names gpui-component's theme files take.
fn known_names() -> Map<String, Json> {
    match serde_json::to_value(ThemeConfigColors::default()) {
        Ok(Json::Object(names)) => names,
        _ => Map::new(),
    }
}

/// Put the color `name` = `value` in `out`, or the colors of a nested
/// record under `name.`.
fn collect(
    name: &str,
    value: &Value,
    known: &Map<String, Json>,
    out: &mut Map<String, Json>,
) -> Result<(), ThemeColorsError> {
    if let Value::Record { val, .. } = value {
        return collect_record(name, val, known, out);
    }
    if !known.contains_key(name) {
        return Err(ThemeColorsError::UnknownName {
            name: name.to_string(),
            span: value.span(),
        });
    }
    let color = value
        .as_str()
        .ok()
        .filter(|c| try_parse_color(c).is_ok())
        .ok_or_else(|| ThemeColorsError::NotAColor {
            name: name.to_string(),
            span: value.span(),
        })?;
    out.insert(name.to_string(), Json::String(color.to_string()));
    Ok(())
}

fn collect_record(
    prefix: &str,
    record: &Record,
    known: &Map<String, Json>,
    out: &mut Map<String, Json>,
) -> Result<(), ThemeColorsError> {
    record
        .iter()
        .try_for_each(|(k, v)| collect(&format!("{prefix}.{k}"), v, known, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(pairs: &[(&str, Value)]) -> Value {
        Value::test_record(
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.clone()))
                .collect(),
        )
    }

    fn base() -> Rc<ThemeConfig> {
        Rc::new(ThemeConfig::default())
    }

    #[test]
    fn flat_nested_and_per_theme_colors_apply() {
        let colors = ThemeColors::from_value(&record(&[
            ("background", Value::test_string("#102030")),
            (
                "primary",
                record(&[("background", Value::test_string("#405060"))]),
            ),
            (
                "dark",
                record(&[("background", Value::test_string("#000000"))]),
            ),
        ]))
        .expect("valid colors");

        let light = colors.over(&base(), ThemeMode::Light);
        assert_eq!(light.colors.background.as_deref(), Some("#102030"));
        assert_eq!(light.colors.primary.as_deref(), Some("#405060"));
        let dark = colors.over(&base(), ThemeMode::Dark);
        assert_eq!(
            dark.colors.background.as_deref(),
            Some("#000000"),
            "dark wins"
        );
        assert!(colors.sets("primary.background", ThemeMode::Dark));
        assert!(!colors.sets("border", ThemeMode::Dark));
    }

    #[test]
    fn no_colors_keeps_the_base_theme() {
        let base = base();
        let same = ThemeColors::default().over(&base, ThemeMode::Light);
        assert!(Rc::ptr_eq(&base, &same));
    }

    #[test]
    fn unknown_names_and_bad_colors_are_refused() {
        let unknown =
            ThemeColors::from_value(&record(&[("backgrund", Value::test_string("#fff"))]));
        assert!(matches!(
            unknown,
            Err(ThemeColorsError::UnknownName { name, .. }) if name == "backgrund"
        ));
        let bad = ThemeColors::from_value(&record(&[(
            "primary",
            record(&[("background", Value::test_int(3))]),
        )]));
        assert!(matches!(
            bad,
            Err(ThemeColorsError::NotAColor { name, .. }) if name == "primary.background"
        ));
        let not_record = ThemeColors::from_value(&Value::test_string("dark"));
        assert!(matches!(
            not_record,
            Err(ThemeColorsError::NotARecord { .. })
        ));
    }
}
