//! The one closure contract every hook shares: button clicks, `--on-change`,
//! `--on-select`, `--on-submit`, `gui bind`, menu actions and the
//! `gui run --refresh` closure.
//!
//! A hook gets the state record as `$in`, and as its first parameter when it
//! declares one. Its return value decides what happens:
//!
//! - `null` (or no output): nothing changes.
//! - `{action: submit, selected?: any}`: close the window; `gui run`
//!   returns the state record with that `selected`.
//! - `{action: quit}`: close the window.
//! - `{action: update, values?: record, data?: any, title?: string}`:
//!   set widget values by id, replace the shared data, retitle the window.
//!   It may also carry `select` (highlight rows by index), `scroll` (bring
//!   a preview's line into view), `focus` (a widget id), `dialog`
//!   (`{title?, markdown}`), `panel` (the same, docked on the right, or null
//!   to close it) and `vars` (entries of the hook's own record).
//! - `{action: notify, message: string, level?: string}`: show a toast.
//!   It may also carry everything `update` does.
//! - `{action: confirm, message: string, title?: string}`: ask OK or
//!   Cancel, then run the same hook again with the event
//!   `{id, kind: confirm, value: bool, message}`, where `id` is the widget
//!   that asked.
//! - anything else replaces the shared data, so every widget showing the
//!   pipeline's data redraws (the `tui` contract).

use nu_protocol::{Record, Span, Value};
use serde::{Deserialize, Serialize};

use super::theme::ThemeChoice;

/// How loud a notification is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Level {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

impl Level {
    pub fn parse(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "success" | "ok" => Level::Success,
            "warning" | "warn" => Level::Warning,
            "error" | "danger" => Level::Error,
            _ => Level::Info,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Success => "success",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

/// A notification a hook asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub message: String,
    pub level: Level,
}

/// Markdown under an optional title, which a hook shows in a dialog or in
/// the panel docked on the right. `gui panel` stores one in the `gui` value,
/// so it is serde data too.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarkdownPage {
    pub title: Option<String>,
    pub markdown: String,
}

impl MarkdownPage {
    /// `{title, markdown}`, as the state record and `gui debug` show it.
    pub fn to_value(&self, span: Span) -> Value {
        let mut rec = Record::new();
        rec.push(
            "title",
            self.title
                .clone()
                .map_or_else(|| Value::nothing(span), |t| Value::string(t, span)),
        );
        rec.push("markdown", Value::string(self.markdown.clone(), span));
        Value::record(rec, span)
    }
}

/// A question a hook asked with `{action: confirm}`.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub title: Option<String>,
    pub message: String,
}

impl Question {
    /// `{title, message}`, as `gui debug` shows it.
    pub fn to_value(&self, span: Span) -> Value {
        let mut rec = Record::new();
        rec.push(
            "title",
            self.title
                .clone()
                .map_or_else(|| Value::nothing(span), |t| Value::string(t, span)),
        );
        rec.push("message", Value::string(self.message.clone(), span));
        Value::record(rec, span)
    }
}

/// The row a hook's `select` highlights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowPick {
    /// The row at this place in the widget's data, wherever a sort shows it.
    Index(usize),
    /// The row shown at this place, after searches and the sort. Past the
    /// last row it is the last row.
    Position(usize),
    /// No row.
    Clear,
}

/// Changes a hook asked for without closing the window.
#[derive(Debug, Clone, Default)]
pub struct Update {
    /// The theme to draw the window in.
    pub theme: Option<ThemeChoice>,
    /// Widget id and the value to give it.
    pub values: Vec<(String, Value)>,
    /// Widget id and the row to highlight.
    pub select: Vec<(String, RowPick)>,
    /// Preview id and the line to bring into view, counted from 1.
    pub scroll: Vec<(String, usize)>,
    /// The widget to give keyboard focus.
    pub focus: Option<String>,
    pub dialog: Option<MarkdownPage>,
    /// The docked panel: `Some(None)` closes it, and `None` leaves it be.
    pub panel: Option<Option<MarkdownPage>>,
    /// Entries to set in the record hooks get as `vars`.
    pub vars: Vec<(String, Value)>,
    /// New shared data.
    pub data: Option<Value>,
    pub title: Option<String>,
    pub notice: Option<Notice>,
}

/// What a hook's return value means.
#[derive(Debug, Clone)]
pub enum Outcome {
    Nothing,
    Submit(Option<Value>),
    Quit,
    /// Boxed: an update is much bigger than the other outcomes.
    Update(Box<Update>),
    /// Ask OK or Cancel, and give the answer to the same hook.
    Confirm(Question),
    /// The hook failed; the message is shown as an error toast.
    Error(String),
}

impl Outcome {
    /// One line saying what the hook asked for, for the inspector's log.
    pub fn summary(&self) -> String {
        match self {
            Outcome::Nothing => "returned nothing".into(),
            Outcome::Submit(_) => "submitted the window".into(),
            Outcome::Quit => "quit the window".into(),
            Outcome::Error(message) => format!("failed: {message}"),
            Outcome::Confirm(question) => format!("asked {:?}", question.message),
            Outcome::Update(update) => {
                let mut parts = Vec::new();
                if !update.values.is_empty() {
                    let ids: Vec<&str> = update.values.iter().map(|(id, _)| id.as_str()).collect();
                    parts.push(format!("set {}", ids.join(", ")));
                }
                if let Some(data) = &update.data {
                    parts.push(format!(
                        "replaced the data with {}",
                        super::text::shape(data)
                    ));
                }
                for (id, row) in &update.select {
                    parts.push(match row {
                        RowPick::Index(row) => format!("selected row {row} of {id}"),
                        RowPick::Position(at) => format!("selected the row shown at {at} in {id}"),
                        RowPick::Clear => format!("cleared the selection of {id}"),
                    });
                }
                for (id, line) in &update.scroll {
                    parts.push(format!("scrolled {id} to line {line}"));
                }
                if let Some(id) = &update.focus {
                    parts.push(format!("focused {id}"));
                }
                if !update.vars.is_empty() {
                    let names: Vec<&str> = update.vars.iter().map(|(k, _)| k.as_str()).collect();
                    parts.push(format!("set vars {}", names.join(", ")));
                }
                if update.dialog.is_some() {
                    parts.push("opened a dialog".into());
                }
                match &update.panel {
                    Some(Some(_)) => parts.push("docked a panel".into()),
                    Some(None) => parts.push("closed the panel".into()),
                    None => {}
                }
                if let Some(title) = &update.title {
                    parts.push(format!("retitled the window {title:?}"));
                }
                if let Some(theme) = update.theme {
                    parts.push(format!("switched to the {} theme", theme.name()));
                }
                if let Some(notice) = &update.notice {
                    let article = match notice.level {
                        Level::Info | Level::Error => "an",
                        Level::Success | Level::Warning => "a",
                    };
                    parts.push(format!("showed {article} {} toast", notice.level.name()));
                }
                if parts.is_empty() {
                    "asked for an update that changes nothing".into()
                } else {
                    parts.join(", ")
                }
            }
        }
    }
}

/// What a hook's result means: its value interpreted, or its error.
pub fn outcome(result: Result<Value, String>) -> Outcome {
    match result {
        Ok(value) => interpret(value),
        Err(message) => Outcome::Error(message),
    }
}

/// Map a hook's return value onto an [`Outcome`].
pub fn interpret(value: Value) -> Outcome {
    let Value::Record { val, .. } = &value else {
        return match value {
            Value::Nothing { .. } => Outcome::Nothing,
            Value::Error { error, .. } => Outcome::Error(error.to_string()),
            other => Outcome::Update(Box::new(Update {
                data: Some(other),
                ..Update::default()
            })),
        };
    };
    let action = val
        .get("action")
        .and_then(|v| v.as_str().ok())
        .map(str::to_ascii_lowercase);
    match action.as_deref() {
        Some("submit") => Outcome::Submit(val.get("selected").cloned()),
        Some("quit") | Some("close") => Outcome::Quit,
        Some("update") | Some("notify") => match update_fields(val) {
            Ok(update) => Outcome::Update(Box::new(update)),
            Err(message) => Outcome::Error(message),
        },
        Some("confirm") => {
            let text = |name: &str| val.get(name).and_then(|t| t.coerce_string().ok());
            match text("message") {
                Some(message) => Outcome::Confirm(Question {
                    title: text("title"),
                    message,
                }),
                None => Outcome::Error("confirm needs a message to ask".into()),
            }
        }
        _ => Outcome::Update(Box::new(Update {
            data: Some(value.clone()),
            ..Update::default()
        })),
    }
}

/// The fields of an `update` or `notify` record.
///
/// # Errors
///
/// Returns the message to show when `theme` isn't light, dark or system,
/// or when `select`, `scroll`, `focus`, `dialog`, `panel` or `vars` has the
/// wrong shape.
fn update_fields(rec: &Record) -> Result<Update, String> {
    let values = entries(rec, "values")?;
    let select = entries(rec, "select")?
        .into_iter()
        .map(|(id, v)| {
            let pick = match &v {
                Value::Nothing { .. } => Some(RowPick::Clear),
                Value::Record { val, .. } => match (val.get("position"), val.get("index")) {
                    (Some(at), None) => count(at, 0).map(RowPick::Position),
                    (None, Some(row)) => count(row, 0).map(RowPick::Index),
                    _ => None,
                },
                v => count(v, 0).map(RowPick::Index),
            };
            pick.map(|pick| (id.clone(), pick))
                .ok_or_else(|| format!("select.{id} is a row index, {{position: n}} or null"))
        })
        .collect::<Result<_, _>>()?;
    let scroll = entries(rec, "scroll")?
        .into_iter()
        .map(|(id, v)| {
            count(&v, 1)
                .map(|line| (id.clone(), line))
                .ok_or_else(|| format!("scroll.{id} is a line number from 1"))
        })
        .collect::<Result<_, _>>()?;
    let focus = rec
        .get("focus")
        .map(|v| v.as_str().map(String::from))
        .transpose()
        .map_err(|_| "focus is a widget id".to_string())?;
    let dialog = rec
        .get("dialog")
        .map(|v| page_of("dialog", v))
        .transpose()?;
    let panel = match rec.get("panel") {
        None => None,
        Some(Value::Nothing { .. }) => Some(None),
        Some(v) => Some(Some(page_of("panel", v)?)),
    };
    let notice = rec
        .get("message")
        .and_then(|m| m.coerce_string().ok())
        .map(|message| Notice {
            message,
            level: rec
                .get("level")
                .and_then(|l| l.as_str().ok())
                .map(Level::parse)
                .unwrap_or_default(),
        });
    let theme = match rec.get("theme") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .ok()
                .and_then(ThemeChoice::parse)
                .ok_or_else(|| {
                    format!(
                        "theme is light, dark or system, not {}",
                        v.to_debug_string()
                    )
                })?,
        ),
    };
    Ok(Update {
        theme,
        values,
        select,
        scroll,
        focus,
        dialog,
        panel,
        vars: entries(rec, "vars")?,
        data: rec.get("data").cloned(),
        title: rec.get("title").and_then(|t| t.coerce_string().ok()),
        notice,
    })
}

/// The entries of the record field `name`, or none when it's missing.
///
/// # Errors
///
/// Returns the message to show when the field isn't a record.
fn entries(rec: &Record, name: &str) -> Result<Vec<(String, Value)>, String> {
    match rec.get(name) {
        None | Some(Value::Nothing { .. }) => Ok(Vec::new()),
        Some(Value::Record { val, .. }) => {
            Ok(val.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        }
        Some(other) => Err(format!("{name} is a record, not {}", other.get_type())),
    }
}

/// `v` as a whole number of at least `min`.
fn count(v: &Value, min: usize) -> Option<usize> {
    v.as_int()
        .ok()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n >= min)
}

/// A hook's `dialog` or `panel` field, named `field`:
/// `{title?: string, markdown: string}`.
///
/// # Errors
///
/// Returns the message to show when it isn't such a record.
fn page_of(field: &str, v: &Value) -> Result<MarkdownPage, String> {
    let bad = || format!("{field} is {{title?: string, markdown: string}}");
    let rec = v.as_record().map_err(|_| bad())?;
    let text = |name: &str| rec.get(name).and_then(|t| t.coerce_string().ok());
    Ok(MarkdownPage {
        title: text("title"),
        markdown: text("markdown").ok_or_else(bad)?,
    })
}

/// `{id, kind, value}`: which widget fired the hook and how.
pub fn event_record(id: &str, kind: &str, value: Value, span: Span) -> Value {
    let mut rec = Record::new();
    rec.push("id", Value::string(id, span));
    rec.push("kind", Value::string(kind, span));
    rec.push("value", value);
    Value::record(rec, span)
}

/// The widget id and event kind in an [`event_record`]. The id is empty
/// for a key or a refresh tick, which no widget fires.
///
/// # Returns
///
/// `(id, kind)`, or `None` when `event` isn't an event record.
pub fn event_of(event: &Value) -> Option<(&str, &str)> {
    let event = event.as_record().ok()?;
    let field = |name: &str| event.get(name).and_then(|v| v.as_str().ok());
    Some((field("id")?, field("kind")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(pairs: &[(&str, Value)]) -> Value {
        let mut r = Record::new();
        for (k, v) in pairs {
            r.push(*k, v.clone());
        }
        Value::test_record(r)
    }

    #[test]
    fn confirm_asks_its_message() {
        let asked = interpret(record(&[
            ("action", Value::test_string("confirm")),
            ("message", Value::test_string("Delete it?")),
        ]));
        assert!(matches!(
            asked,
            Outcome::Confirm(Question { title: None, message }) if message == "Delete it?"
        ));
        let silent = interpret(record(&[("action", Value::test_string("confirm"))]));
        assert!(matches!(silent, Outcome::Error(_)));
    }

    #[test]
    fn nothing_is_a_no_op() {
        assert!(matches!(interpret(Value::test_nothing()), Outcome::Nothing));
    }

    #[test]
    fn action_records_close_the_window() {
        let submit = record(&[
            ("action", Value::test_string("submit")),
            ("selected", Value::test_int(3)),
        ]);
        assert!(matches!(interpret(submit), Outcome::Submit(Some(v)) if v == Value::test_int(3)));
        let quit = record(&[("action", Value::test_string("quit"))]);
        assert!(matches!(interpret(quit), Outcome::Quit));
    }

    #[test]
    fn update_sets_values_and_notifies() {
        let values = record(&[("status", Value::test_string("saved"))]);
        let out = interpret(record(&[
            ("action", Value::test_string("notify")),
            ("message", Value::test_string("Saved")),
            ("level", Value::test_string("success")),
            ("values", values),
        ]));
        let Outcome::Update(update) = out else {
            panic!("expected an update");
        };
        assert_eq!(update.values.len(), 1);
        assert_eq!(
            update.notice,
            Some(Notice {
                message: "Saved".into(),
                level: Level::Success
            })
        );
    }

    #[test]
    fn other_values_replace_data() {
        let list = Value::test_list(vec![Value::test_int(1)]);
        assert!(matches!(interpret(list), Outcome::Update(u) if u.data.is_some()));
        // A record without an action is data too.
        let rec = record(&[("name", Value::test_string("a"))]);
        assert!(matches!(interpret(rec), Outcome::Update(u) if u.data.is_some()));
    }

    #[test]
    fn an_update_selects_scrolls_focuses_and_keeps_vars() {
        let out = interpret(record(&[
            ("action", Value::test_string("update")),
            (
                "select",
                record(&[
                    ("t", Value::test_int(3)),
                    ("l", Value::test_nothing()),
                    ("s", record(&[("position", Value::test_int(2))])),
                ]),
            ),
            ("scroll", record(&[("p", Value::test_int(12))])),
            ("focus", Value::test_string("box")),
            (
                "dialog",
                record(&[("markdown", Value::test_string("# Hi"))]),
            ),
            ("panel", Value::test_nothing()),
            ("vars", record(&[("depth", Value::test_int(2))])),
        ]));
        let Outcome::Update(update) = out else {
            panic!("expected an update, got {out:?}");
        };
        assert_eq!(
            update.select,
            vec![
                ("t".to_string(), RowPick::Index(3)),
                ("l".to_string(), RowPick::Clear),
                ("s".to_string(), RowPick::Position(2)),
            ]
        );
        assert_eq!(update.scroll, vec![("p".to_string(), 12)]);
        assert_eq!(update.focus.as_deref(), Some("box"));
        assert_eq!(
            update.dialog,
            Some(MarkdownPage {
                title: None,
                markdown: "# Hi".into()
            })
        );
        assert_eq!(update.panel, Some(None));
        assert_eq!(update.vars, vec![("depth".to_string(), Value::test_int(2))]);
    }

    #[test]
    fn badly_shaped_update_fields_are_errors() {
        let cases = [
            ("select", record(&[("t", Value::test_int(-1))]), "row index"),
            (
                "select",
                record(&[("t", record(&[("row", Value::test_int(1))]))]),
                "position",
            ),
            (
                "scroll",
                record(&[("p", Value::test_int(0))]),
                "line number",
            ),
            ("focus", Value::test_int(1), "widget id"),
            ("dialog", Value::test_string("hi"), "markdown"),
            (
                "panel",
                record(&[("title", Value::test_string("x"))]),
                "panel is",
            ),
            ("vars", Value::test_list(vec![]), "vars is a record"),
        ];
        for (field, value, message) in cases {
            let out = interpret(record(&[
                ("action", Value::test_string("update")),
                (field, value),
            ]));
            assert!(
                matches!(&out, Outcome::Error(m) if m.contains(message)),
                "{field}: {out:?}"
            );
        }
    }

    #[test]
    fn an_update_can_change_the_theme() {
        let dark = interpret(record(&[
            ("action", Value::test_string("update")),
            ("theme", Value::test_string("Dark")),
        ]));
        assert!(matches!(dark, Outcome::Update(u) if u.theme == Some(ThemeChoice::Dark)));
        let bad = interpret(record(&[
            ("action", Value::test_string("update")),
            ("theme", Value::test_string("blue")),
        ]));
        assert!(
            matches!(&bad, Outcome::Error(m) if m.contains("light, dark or system")),
            "{bad:?}"
        );
    }
}
