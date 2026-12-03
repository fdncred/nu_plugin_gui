//! Values colored by their type, as `table` colors them: the `string`, `int`,
//! `bool`, `filesize` and other entries of `$env.config.color_config`, over
//! Nushell's defaults, and `header` for column headers.
//!
//! An entry that is a closure works out a color for each value. Running it
//! takes a trip to the shell, so it runs once per distinct value, in the
//! background: a value shows plain until its color arrives, and the color
//! is kept for the rest of the window's life.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use nu_protocol::engine::Closure;
use nu_protocol::{Config, Record, Value};

use super::ansi;
use super::paint::Style;

/// A value a color closure is asked about: its entry's name and its text.
type ColorKey = (&'static str, String);

/// `color_config`'s styles by entry name.
#[derive(Debug, Clone, Default)]
pub struct TypeColors {
    styles: HashMap<String, Style>,
    /// The entries that are closures, by name.
    closures: HashMap<&'static str, Closure>,
    /// What the closures answered. Clones share it.
    computed: Arc<Mutex<Computed>>,
}

/// The colors the closures gave, and the values still to ask about.
#[derive(Debug, Default)]
struct Computed {
    /// `None` while the closure hasn't answered, or when its answer isn't
    /// a color.
    styles: HashMap<ColorKey, Option<Style>>,
    wanted: Vec<(ColorKey, Value)>,
    /// Told when a value is first wanted, so the asking happens at once.
    wake: Option<UnboundedSender<()>>,
}

/// A color closure to run for one value; give its answer to
/// [`TypeColors::answer`].
#[derive(Debug, Clone)]
pub struct ColorAsk {
    pub closure: Closure,
    pub value: Value,
    key: ColorKey,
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
        let closures = entries
            .iter()
            .filter_map(|(name, v)| match v {
                Value::Closure { val, .. } => Some((type_entry(name)?, (**val).clone())),
                _ => None,
            })
            .collect();
        let styles = nu_color_config::get_color_map(&entries)
            .into_iter()
            .filter_map(|(name, style)| Some((name, from_terminal(style.prefix())?)))
            .collect();
        Self {
            styles,
            closures,
            computed: Arc::default(),
        }
    }

    /// Whether any entry is a closure, so values may want asking about.
    pub fn has_closures(&self) -> bool {
        !self.closures.is_empty()
    }

    /// A receiver told each time a value first needs its closure run. Each
    /// call replaces the one before.
    pub fn watch(&self) -> UnboundedReceiver<()> {
        let (tx, rx) = unbounded();
        if let Ok(mut computed) = self.computed.lock() {
            computed.wake = Some(tx);
        }
        rx
    }

    /// The values whose closures haven't been asked yet; each is asked once.
    pub fn take_wanted(&self) -> Vec<ColorAsk> {
        let Ok(mut computed) = self.computed.lock() else {
            return Vec::new();
        };
        std::mem::take(&mut computed.wanted)
            .into_iter()
            .filter_map(|(key, value)| {
                Some(ColorAsk {
                    closure: self.closures.get(key.0)?.clone(),
                    value,
                    key,
                })
            })
            .collect()
    }

    /// Keep what a closure answered for a value: a color name or a
    /// `{fg bg attr}` record, as `color_config` takes them. Anything else,
    /// an error included, leaves the value plain.
    pub fn answer(&self, ask: &ColorAsk, answer: Option<&Value>) {
        let style = answer.and_then(|color| {
            let entry = HashMap::from([(String::new(), color.clone())]);
            from_terminal(nu_color_config::get_color_map(&entry).remove("")?.prefix())
        });
        if let Ok(mut computed) = self.computed.lock() {
            computed.styles.insert(ask.key.clone(), style);
        }
    }

    /// The style of the entry `name`, such as `header`.
    pub fn named(&self, name: &str) -> Option<Style> {
        self.styles.get(name).copied()
    }

    /// The style `value` is drawn in, by its type; `None` for plain. A
    /// type whose entry is a closure is plain until the closure answers
    /// for this value (see [`TypeColors::take_wanted`]).
    pub fn style(&self, value: &Value) -> Option<Style> {
        if let Value::Custom { val, .. } = value {
            return self.named(&val.type_name());
        }
        let name = type_name(value)?;
        match self.closures.get(name) {
            Some(_) => self.computed_style(name, value),
            None => self.named(name),
        }
    }

    /// What the closure for entry `name` answered for `value`. The first
    /// time a value is seen it is queued for asking.
    fn computed_style(&self, name: &'static str, value: &Value) -> Option<Style> {
        let key = (name, value.to_expanded_string(", ", &Config::default()));
        let mut computed = self.computed.lock().ok()?;
        if let Some(style) = computed.styles.get(&key) {
            return *style;
        }
        computed.styles.insert(key.clone(), None);
        computed.wanted.push((key, value.clone()));
        if computed.wanted.len() == 1
            && let Some(wake) = &computed.wake
        {
            let _ = wake.unbounded_send(());
        }
        None
    }
}

/// A terminal style as this crate draws it, from the escape sequence that
/// starts it: the one form both sides share.
fn from_terminal(prefix: impl std::fmt::Display) -> Option<Style> {
    let painted = ansi::parse(&format!("{prefix}x"))?;
    Some(painted.spans().first()?.1)
}

/// The `color_config` entry a value of this type takes; `None` for errors
/// and custom values, whose entry is their own type name.
fn type_name(value: &Value) -> Option<&'static str> {
    Some(match value {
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
        Value::Custom { .. } | Value::Error { .. } => return None,
    })
}

/// The entry name `name` as [`type_name`] gives it, for the entries a value
/// can take; `None` for the rest (`header`, `row_index`, ...). Custom
/// values take their type's own entry, which can't be a closure here.
fn type_entry(name: &str) -> Option<&'static str> {
    TYPE_ENTRIES.iter().copied().find(|entry| *entry == name)
}

/// The `color_config` entries named after a value type.
const TYPE_ENTRIES: [&str; 15] = [
    "bool",
    "int",
    "float",
    "filesize",
    "duration",
    "datetime",
    "range",
    "string",
    "glob",
    "record",
    "list",
    "closure",
    "nothing",
    "binary",
    "cell-path",
];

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
    fn a_closure_entry_is_asked_once_per_value_and_its_answer_kept() {
        let closure = nu_protocol::engine::Closure {
            block_id: nu_protocol::BlockId::new(0),
            captures: Vec::new(),
        };
        let colors = TypeColors::new(Some(&config(&[("int", Value::test_closure(closure))])));
        assert!(colors.has_closures());
        let mut woken = colors.watch();

        assert_eq!(colors.style(&Value::test_int(5)), None, "plain at first");
        assert_eq!(colors.style(&Value::test_int(5)), None);
        assert_eq!(colors.style(&Value::test_int(6)), None);
        assert!(woken.try_recv().is_ok(), "the first value wakes the asker");
        let asks = colors.take_wanted();
        assert_eq!(asks.len(), 2, "5 once, and 6");
        assert!(colors.take_wanted().is_empty());

        colors.answer(&asks[0], Some(&Value::test_string("red")));
        colors.answer(&asks[1], Some(&Value::test_int(3)));
        let five = colors.style(&Value::test_int(5)).expect("red");
        assert_eq!(five.foreground, Some(Color::Red));
        assert_eq!(colors.style(&Value::test_int(6)), None, "not a color");
        assert!(
            colors.take_wanted().is_empty(),
            "answered values aren't asked again"
        );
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
