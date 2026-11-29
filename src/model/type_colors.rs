//! Values colored by their type, as `table` colors them: the `string`, `int`,
//! `bool`, `filesize` and other entries of `$env.config.color_config`, over
//! Nushell's defaults, and `header` for column headers. An entry that is a
//! closure, which works out a color for each value, is left out: it would
//! take a trip to the shell for every cell.

use std::collections::HashMap;

use nu_protocol::{Config, Record, Value};

use super::ansi;
use super::paint::Style;

/// `color_config`'s styles by entry name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TypeColors {
    styles: HashMap<String, Style>,
}

impl TypeColors {
    /// # Arguments
    ///
    /// * `color_config` - `$env.config.color_config`, or `None` for Nushell's
    ///   defaults alone
    pub fn new(color_config: Option<&Record>) -> Self {
        let mut entries = Config::default().color_config;
        if let Some(record) = color_config {
            entries.extend(record.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        let styles = nu_color_config::get_color_map(&entries)
            .into_iter()
            // The parsed styles are terminal styles; their escape sequence is
            // the one form both sides share.
            .filter_map(|(name, style)| {
                let painted = ansi::parse(&format!("{}x", style.prefix()))?;
                Some((name, painted.spans().first()?.1))
            })
            .collect();
        Self { styles }
    }

    /// The style of the entry `name`, such as `header`.
    pub fn named(&self, name: &str) -> Option<Style> {
        self.styles.get(name).copied()
    }

    /// The style `value` is drawn in, by its type; `None` for plain.
    pub fn style(&self, value: &Value) -> Option<Style> {
        let name = match value {
            Value::Bool { .. } => "bool",
            Value::Int { .. } => "int",
            Value::Float { .. } => "float",
            Value::Filesize { .. } => "filesize",
            Value::Duration { .. } => "duration",
            Value::Date { .. } => "datetime",
            Value::Range { .. } => "range",
            Value::String { .. } => "string",
            Value::Glob { .. } => "glob",
            Value::Record { .. } => "record",
            Value::List { .. } => "list",
            Value::Closure { .. } => "closure",
            Value::Nothing { .. } => "nothing",
            Value::Binary { .. } => "binary",
            Value::CellPath { .. } => "cell-path",
            Value::Custom { val, .. } => return self.named(&val.type_name()),
            Value::Error { .. } => return None,
        };
        self.named(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lscolors::Color;

    fn config(entries: &[(&str, Value)]) -> Record {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[test]
    fn the_shells_entries_override_the_defaults() {
        let colors = TypeColors::new(Some(&config(&[
            ("bool", Value::test_string("light_cyan")),
            ("int", Value::test_string("#102030")),
            ("string", Value::test_string("default")),
            ("header", Value::test_string("green_bold")),
        ])));

        let bool_style = colors.style(&Value::test_bool(true)).expect("bool");
        assert_eq!(bool_style.foreground, Some(Color::BrightCyan));
        let int_style = colors.style(&Value::test_int(1)).expect("int");
        assert_eq!(int_style.foreground, Some(Color::RGB(0x10, 0x20, 0x30)));
        assert_eq!(
            colors.style(&Value::test_string("s")),
            None,
            "default is plain"
        );
        let header = colors.named("header").expect("header");
        assert_eq!(header.foreground, Some(Color::Green));
        assert!(header.font_style.bold);
    }

    #[test]
    fn records_are_entries_too() {
        let mut fg_bg = Record::new();
        fg_bg.push("fg", Value::test_string("red"));
        fg_bg.push("bg", Value::test_string("blue"));
        let colors = TypeColors::new(Some(&config(&[
            ("filesize", Value::test_record(fg_bg)),
            ("duration", Value::test_string("yellow")),
        ])));
        let size = colors.style(&Value::test_filesize(1)).expect("filesize");
        assert_eq!(size.foreground, Some(Color::Red));
        assert_eq!(size.background, Some(Color::Blue));
        let dur = colors.style(&Value::test_duration(1)).expect("duration");
        assert_eq!(dur.foreground, Some(Color::Yellow));
    }

    #[test]
    fn without_a_config_the_defaults_apply() {
        let colors = TypeColors::new(None);
        assert_eq!(
            colors.named("header"),
            TypeColors::new(Some(&Record::new())).named("header")
        );
        assert_eq!(
            colors.style(&Value::test_nothing()),
            colors.named("nothing")
        );
    }
}
