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
        Some("update") | Some("notify") => Outcome::Update(update_fields(val)),
        _ => Outcome::Update(Update {
            data: Some(value.clone()),
            ..Update::default()
        }),
    }
}

fn update_fields(rec: &Record) -> Update {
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
    Update {
        values,
        data: rec.get("data").cloned(),
        title: rec.get("title").and_then(|t| t.coerce_string().ok()),
        notice,
    }
}

/// `{id, kind, value}`: which widget fired the hook and how.
pub fn event_record(id: &str, kind: &str, value: Value, span: Span) -> Value {
    let mut rec = Record::new();
    rec.push("id", Value::string(id, span));
    rec.push("kind", Value::string(kind, span));
    rec.push("value", value);
    Value::record(rec, span)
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
}
