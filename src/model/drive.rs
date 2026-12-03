//! Driving a [`Session`] without a window, for `gui debug`.

use std::collections::VecDeque;

use nu_protocol::engine::Closure;
use nu_protocol::shell_error::generic::GenericError;
use nu_protocol::{Record, ShellError, Span, Value};

use super::app::widget_record;
use super::session::{Effect, Event, Session, Sort};
use super::widget::{Kind, Widget};

/// Most effects one `gui debug` call carries out. Hooks that keep setting
/// values that trigger each other would otherwise never stop.
const MAX_EFFECTS: usize = 10_000;

/// Carry out `effects` and everything they lead to, evaluating closures
/// with `eval`. Stops early once the session closes.
pub fn drain(
    session: &mut Session,
    effects: Vec<Effect>,
    eval: &mut dyn FnMut(&Closure, Value) -> Result<Value, String>,
    span: Span,
) -> Result<(), ShellError> {
    let mut queue: VecDeque<Effect> = effects.into();
    let mut done = 0;
    while let Some(effect) = queue.pop_front() {
        done += 1;
        if done > MAX_EFFECTS {
            return Err(ShellError::Generic(GenericError::new(
                "Hooks don't settle",
                format!("more than {MAX_EFFECTS} hook and source runs for one event"),
                span,
            )));
        }
        match effect {
            Effect::Hook { closure, event } => {
                let result = eval(&closure, session.state_record(Some(event.clone())));
                queue.extend(session.hook_done(&closure, &event, result));
            }
            Effect::Source {
                id,
                generation,
                closure,
                input,
            } => {
                let result = eval(&closure, input);
                queue.extend(session.source_done(&id, generation, result));
            }
            Effect::Notify(_)
            | Effect::Focus(_)
            | Effect::Dialog(_)
            | Effect::Confirm(_)
            | Effect::Title(_)
            | Effect::Theme(_)
            | Effect::Close => {}
        }
    }
    Ok(())
}

/// Turn one `--events` record into an [`Event`].
///
/// `{click: id}`, `{change: id, value: v}`, `{submit: id}`,
/// `{select: id, index: n}`, `{select: id, path: 'a.b'}`,
/// `{check: id, index: n, on?: bool}`, `{page: tab-id, index: n}`,
/// `{focus: id}`, `{key: 'cmd-s'}`, `{menu: id, path: [0 1]}` (indexes or
/// item names), `{refresh: true}`, `{confirm: bool}` (OK or Cancel on a
/// hook's question), `{close: true}`.
pub fn parse_event(session: &Session, value: &Value) -> Result<Event, ShellError> {
    let span = value.span();
    let bad = |msg: String| {
        ShellError::Generic(
            GenericError::new("Invalid debug event", msg, span).with_help(
                "events look like {click: id}, {change: id, value: v}, {select: id, index: n}, {key: cmd-s}",
            ),
        )
    };
    let rec = value
        .as_record()
        .map_err(|_| bad(format!("expected a record, got {}", value.get_type())))?;
    let str_field = |name: &str| -> Result<String, ShellError> {
        rec.get(name)
            .ok_or_else(|| bad(format!("missing '{name}'")))?
            .coerce_string()
            .map_err(|_| bad(format!("'{name}' must be a string")))
    };
    let index_field = |name: &str| -> Result<Option<usize>, ShellError> {
        match rec.get(name) {
            None | Some(Value::Nothing { .. }) => Ok(None),
            Some(v) => {
                let n = v
                    .as_int()
                    .map_err(|_| bad(format!("'{name}' must be an int")))?;
                usize::try_from(n)
                    .map(Some)
                    .map_err(|_| bad(format!("'{name}' can't be negative")))
            }
        }
    };
    let known = |id: &str| -> Result<(), ShellError> {
        if session.widget(id).is_some() {
            Ok(())
        } else {
            Err(bad(format!("no widget has the id '{id}'")))
        }
    };
    let Some((kind, _)) = rec.iter().next() else {
        return Err(bad("the record is empty".into()));
    };
    let event = match kind.as_str() {
        "click" => {
            let id = str_field("click")?;
            known(&id)?;
            Event::Click(id)
        }
        "change" | "set" => {
            let id = str_field(kind)?;
            known(&id)?;
            let value = rec
                .get("value")
                .cloned()
                .ok_or_else(|| bad("missing 'value'".into()))?;
            Event::Change(id, value)
        }
        "submit" => {
            let id = str_field("submit")?;
            known(&id)?;
            Event::Submit(id)
        }
        "select" => {
            let id = str_field("select")?;
            known(&id)?;
            match rec.get("path") {
                Some(p) => Event::HighlightPath(
                    id,
                    Some(
                        p.coerce_string()
                            .map_err(|_| bad("'path' must be a string".into()))?,
                    ),
                ),
                None => Event::Highlight(id, index_field("index")?),
            }
        }
        "check" => {
            let id = str_field("check")?;
            known(&id)?;
            let index = index_field("index")?.ok_or_else(|| bad("missing 'index'".into()))?;
            let on = rec
                .get("on")
                .map(|v| v.as_bool())
                .transpose()?
                .unwrap_or(true);
            Event::Check(id, index, on)
        }
        "sort" => {
            let id = str_field("sort")?;
            known(&id)?;
            let sort = match rec.get("column") {
                None | Some(Value::Nothing { .. }) => None,
                Some(column) => Some(Sort {
                    column: column
                        .coerce_string()
                        .map_err(|_| bad("'column' must be a string".into()))?,
                    descending: rec
                        .get("descending")
                        .map(|v| v.as_bool())
                        .transpose()?
                        .unwrap_or(false),
                }),
            };
            Event::Sort(id, sort)
        }
        "page" => {
            let id = str_field("page")?;
            known(&id)?;
            let index = index_field("index")?.ok_or_else(|| bad("missing 'index'".into()))?;
            Event::Page(session.tab_group_of(&id), index)
        }
        "focus" => {
            let id = str_field("focus")?;
            known(&id)?;
            Event::Focus(id)
        }
        "key" => Event::Key(str_field("key")?),
        "menu" => {
            let id = str_field("menu")?;
            known(&id)?;
            let path = rec
                .get("path")
                .ok_or_else(|| bad("missing 'path'".into()))?
                .as_list()
                .map_err(|_| bad("'path' must be a list".into()))?;
            Event::Menu(id.clone(), menu_path(session, &id, path).map_err(bad)?)
        }
        "refresh" => Event::Refresh,
        "close" => Event::Close,
        "confirm" => {
            if session.question().is_none() {
                return Err(bad("no hook asked a question to answer".into()));
            }
            let answer = rec.get("confirm").map(|v| v.as_bool()).transpose()?;
            Event::Confirm(answer.unwrap_or(true))
        }
        other => return Err(bad(format!("unknown event '{other}'"))),
    };
    Ok(event)
}

/// Menu item indexes from a path of indexes or names.
fn menu_path(session: &Session, menu: &str, path: &[Value]) -> Result<Vec<usize>, String> {
    let Some(Widget {
        kind: Kind::Menu { items },
        ..
    }) = session.widget(menu)
    else {
        return Err(format!("'{menu}' is not a menu"));
    };
    let mut level = items.clone();
    let mut out = Vec::new();
    for step in path {
        let index = match step {
            Value::Int { val, .. } => {
                usize::try_from(*val).map_err(|_| "negative index".to_string())?
            }
            other => {
                let name = other
                    .coerce_string()
                    .map_err(|_| "bad menu path step".to_string())?;
                level
                    .iter()
                    .position(|i| i.name == name)
                    .ok_or_else(|| format!("no menu item named '{name}'"))?
            }
        };
        let item = level
            .get(index)
            .cloned()
            .ok_or_else(|| format!("menu index {index} is out of range"))?;
        out.push(index);
        level = item.items;
    }
    Ok(out)
}

/// `gui debug`'s result: the state record plus the widget tree (with what
/// each widget shows), notices, and whether the window would have closed.
pub fn debug_record(session: &Session) -> Value {
    let span = Span::unknown();
    let Value::Record { val, .. } = session.state_record(None) else {
        return Value::nothing(span);
    };
    let mut rec = val.into_owned();
    rec.push(
        "widgets",
        Value::list(
            session
                .app
                .widgets
                .iter()
                .map(|w| debug_widget(session, w))
                .collect(),
            span,
        ),
    );
    rec.push(
        "theme",
        session
            .theme()
            .map_or_else(|| Value::nothing(span), |t| Value::string(t.name(), span)),
    );
    rec.push(
        "notices",
        Value::list(
            session
                .notices
                .iter()
                .map(|n| {
                    let mut r = Record::new();
                    r.push("level", Value::string(n.level.name(), span));
                    r.push("message", Value::string(n.message.clone(), span));
                    Value::record(r, span)
                })
                .collect(),
            span,
        ),
    );
    rec.push(
        "dialogs",
        Value::list(
            session.dialogs.iter().map(|d| d.to_value(span)).collect(),
            span,
        ),
    );
    rec.push(
        "question",
        session
            .question()
            .map_or_else(|| Value::nothing(span), |q| q.to_value(span)),
    );
    rec.push("closed", Value::bool(session.is_finished(), span));
    Value::record(rec, span)
}

fn debug_widget(session: &Session, w: &Widget) -> Value {
    let span = Span::unknown();
    let Value::Record { val, .. } = widget_record(w, span) else {
        return Value::nothing(span);
    };
    let mut rec = val.into_owned();
    // The children are added below in their debug form; a record crossing
    // the plugin protocol can't repeat a key.
    rec.remove("children");
    match &w.kind {
        Kind::Table(_) | Kind::List(_) | Kind::Log { .. } | Kind::Select(_) | Kind::Radio(_) => {
            rec.push("rows", Value::int(session.rows(&w.id).len() as i64, span));
            rec.push(
                "visible",
                Value::int(session.visible(&w.id).len() as i64, span),
            );
        }
        Kind::Chart(_) => {
            rec.push("rows", Value::int(session.rows(&w.id).len() as i64, span));
        }
        Kind::Tree(_) => {
            let tree = session.tree(&w.id);
            rec.push("nodes", Value::int(tree.nodes.len() as i64, span));
            rec.push(
                "open",
                Value::list(
                    tree.open
                        .into_iter()
                        .map(|p| Value::string(p, span))
                        .collect(),
                    span,
                ),
            );
        }
        Kind::Label(_) | Kind::Markdown { .. } | Kind::Preview { .. } => {
            rec.push("text", Value::string(session.text(&w.id), span));
        }
        _ => {}
    }
    if let Some(r) = session.resolved(&w.id)
        && let Some(err) = &r.error
    {
        rec.push("error", Value::string(err.clone(), span));
    }
    if !w.children.is_empty() {
        rec.push(
            "children",
            Value::list(
                w.children
                    .iter()
                    .map(|c| debug_widget(session, c))
                    .collect(),
                span,
            ),
        );
    }
    Value::record(rec, span)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::PathBuf;
    use std::sync::Arc;

    use nu_protocol::{Config, Value};

    use super::debug_record;
    use crate::model::widget::{Kind, LabelOptions};
    use crate::model::{GuiApp, Session, Widget};

    /// Every record in `value`, at any depth, has unique keys. The plugin
    /// protocol refuses a record that repeats one.
    fn keys_are_unique(value: &Value) -> bool {
        match value {
            Value::Record { val, .. } => {
                let mut seen = HashSet::new();
                val.iter()
                    .all(|(k, v)| seen.insert(k.clone()) && keys_are_unique(v))
            }
            Value::List { vals, .. } => vals.iter().all(keys_are_unique),
            _ => true,
        }
    }

    #[test]
    fn debug_record_has_no_repeated_keys() {
        let label = |id: &str| Widget::new(id.into(), true, Kind::Label(LabelOptions::default()));
        let mut row = Widget::new("row-0".into(), true, Kind::Row { gap: None });
        row.children = vec![label("label-0"), label("label-1")];
        let mut app = GuiApp::new();
        app.push(row);
        let mut session = Session::new(app, PathBuf::from("."), Arc::new(Config::default()), None);
        let _ = session.start();
        assert!(keys_are_unique(&debug_record(&session)));
    }
}
