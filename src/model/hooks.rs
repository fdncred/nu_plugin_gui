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
//! - `{action: notify, message: string, level?: string}`: show a toast.
//!   It may also carry `values`, `data` and `title`.
//! - anything else replaces the shared data, so every widget showing the
//!   pipeline's data redraws (the `tui` contract).

use nu_protocol::{Record, Span, Value};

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

/// Changes a hook asked for without closing the window.
#[derive(Debug, Clone, Default)]
pub struct Update {
    /// The theme to draw the window in.
    pub theme: Option<ThemeChoice>,
    /// Widget id and the value to give it.
    pub values: Vec<(String, Value)>,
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
    Update(Update),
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
            other => Outcome::Update(Update {
                data: Some(other),
                ..Update::default()
            }),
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
            Ok(update) => Outcome::Update(update),
            Err(message) => Outcome::Error(message),
        },
        _ => Outcome::Update(Update {
            data: Some(value.clone()),
            ..Update::default()
        }),
    }
}

/// The fields of an `update` or `notify` record.
///
/// # Errors
///
/// Returns the message to show when `theme` isn't light, dark or system.
fn update_fields(rec: &Record) -> Result<Update, String> {
    let values = match rec.get("values") {
        Some(Value::Record { val, .. }) => {
            val.iter().map(|(id, v)| (id.clone(), v.clone())).collect()
        }
        _ => Vec::new(),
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
        data: rec.get("data").cloned(),
        title: rec.get("title").and_then(|t| t.coerce_string().ok()),
        notice,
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

/// The widget id and event kind in a hook's input, as [`event_record`]
/// wrote them into its state record. The id is empty for a key or a
/// refresh tick, which no widget fires.
///
/// # Returns
///
/// `(id, kind)`, or `None` when the input has no event.
pub fn event_of(input: &Value) -> Option<(&str, &str)> {
    let event = input.as_record().ok()?.get("event")?.as_record().ok()?;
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
        assert!(matches!(
            interpret(list),
            Outcome::Update(Update { data: Some(_), .. })
        ));
        // A record without an action is data too.
        let rec = record(&[("name", Value::test_string("a"))]);
        assert!(matches!(
            interpret(rec),
            Outcome::Update(Update { data: Some(_), .. })
        ));
    }

    #[test]
    fn an_update_can_change_the_theme() {
        let dark = interpret(record(&[
            ("action", Value::test_string("update")),
            ("theme", Value::test_string("Dark")),
        ]));
        assert!(matches!(
            dark,
            Outcome::Update(Update {
                theme: Some(ThemeChoice::Dark),
                ..
            })
        ));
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
