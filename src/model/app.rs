//! The `gui` custom value that builders pass down the pipeline.

use std::collections::{HashMap, HashSet};

use nu_protocol::engine::Closure;
use nu_protocol::shell_error::generic::GenericError;
use nu_protocol::{
    CustomValue, ListStream, PipelineData, Record, ShellError, Signals, Span, Type, Value,
};
use serde::{Deserialize, Serialize};

use super::hooks::MarkdownPage;
use super::widget::{Kind, Widget};

/// Type name of the custom value, as `describe` shows it.
pub const TYPE_NAME: &str = "gui";

/// Most rows a window keeps from a stream, or takes from a range: the
/// newest of a stream, the first of a range, so `1.. | gui table` returns.
pub const MAX_ROWS: usize = 100_000;

/// Drop the oldest rows once there are more than `cap`, an eighth of `cap`
/// at a time, so a list at the cap isn't shifted on every new row. What
/// stays depends only on how many rows arrived, not on how they were
/// batched, so `gui run` and `gui debug` keep the same rows.
///
/// # Returns
///
/// How many rows were dropped.
pub fn trim_front(rows: &mut Vec<Value>, cap: usize) -> usize {
    let batch = (cap / 8).max(1);
    let over = rows.len().saturating_sub(cap);
    let dropped = over - over % batch;
    rows.drain(..dropped);
    dropped
}

/// Names a stream a builder kept unread (see [`crate::stream`]).
///
/// `process` tells plugin processes apart, so a `gui` value kept in a
/// variable across a plugin restart can't name another value's stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StreamId {
    process: u64,
    n: u64,
}

impl StreamId {
    /// The `n`th stream this plugin process kept.
    pub fn new(n: u64) -> Self {
        static PROCESS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
        let process = *PROCESS.get_or_init(|| {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as u64);
            nanos ^ u64::from(std::process::id())
        });
        Self { process, n }
    }
}

/// The `gui` type in signatures.
pub fn gui_type() -> Type {
    Type::Custom(TYPE_NAME.into())
}

/// A `gui bind` entry: a key chord and the hook it runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bind {
    /// GPUI keystroke syntax: `cmd-s`, `ctrl-r`, `f5`, `escape`.
    pub chord: String,
    pub closure: Closure,
}

/// A GUI definition, built up one widget at a time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuiApp {
    /// Root widgets, top to bottom. Menus and status/titlebar labels are
    /// drawn as window chrome instead.
    pub widgets: Vec<Widget>,
    /// The value piped into the first builder. Widgets without data of
    /// their own show it.
    pub data: Value,
    /// The columns of `data` its pipeline metadata marks as paths (`ls`
    /// marks `name`).
    #[serde(default)]
    pub path_columns: Vec<String>,
    #[serde(default)]
    pub binds: Vec<Bind>,
    /// What the panel docked on the right shows when the window opens, from
    /// `gui panel`. Hooks change it from then on.
    #[serde(default)]
    pub panel: Option<MarkdownPage>,
    /// The stream piped into the first builder, kept unread for `gui run`,
    /// which shows it as the shared data.
    #[serde(default)]
    pub stream: Option<StreamId>,
}

impl Default for GuiApp {
    fn default() -> Self {
        Self::new()
    }
}

impl GuiApp {
    pub fn new() -> Self {
        Self {
            widgets: Vec::new(),
            data: Value::nothing(Span::unknown()),
            path_columns: Vec::new(),
            binds: Vec::new(),
            panel: None,
            stream: None,
        }
    }

    /// The `gui` value a builder extends: the piped one, or a new one that
    /// holds the piped data.
    ///
    /// A list stream isn't read: it comes back for the caller to keep (see
    /// [`crate::stream`]), and a byte stream comes back as a stream of its
    /// lines, unless `text` asks for it whole.
    ///
    /// # Arguments
    ///
    /// * `input` - what was piped in
    /// * `text` - read a byte stream whole, as one string: for builders that
    ///   show text (`gui markdown`, `gui label`, ...)
    /// * `span` - the call's span
    ///
    /// # Errors
    ///
    /// When a byte stream read whole fails.
    pub fn from_input(
        input: PipelineData,
        text: bool,
        span: Span,
    ) -> Result<(Self, Option<ListStream>), ShellError> {
        let mut app = Self::new();
        if let Some(meta) = input.metadata_ref() {
            app.path_columns = meta.path_columns.clone();
        }
        match input {
            PipelineData::Empty => {}
            PipelineData::Value(value, _) => {
                if let Some(piped) = Self::from_value(&value) {
                    return Ok((piped.clone(), None));
                }
                if let Value::Range { val, .. } = &value {
                    let rows: Vec<Value> = val
                        .clone()
                        .into_range_iter(span, nu_protocol::Signals::empty())
                        .take(MAX_ROWS)
                        .collect();
                    app.data = Value::list(rows, span);
                } else if !value.is_nothing() {
                    app.data = value;
                }
            }
            // Its rows arrive in this list while the window runs.
            PipelineData::ListStream(stream, _) => {
                app.data = Value::list(Vec::new(), span);
                return Ok((app, Some(stream)));
            }
            PipelineData::ByteStream(stream, _) if !text => {
                app.data = Value::list(Vec::new(), span);
                let lines = stream.lines().map(|lines| {
                    let rows = lines
                        .map_while(Result::ok)
                        .map(move |line| Value::string(line, span));
                    ListStream::new(rows, span, Signals::empty())
                });
                return Ok((app, lines));
            }
            stream @ PipelineData::ByteStream(..) => {
                app.data = stream.into_value(span)?;
            }
        }
        Ok((app, None))
    }

    /// The kept streams this value names, its own and its widgets'.
    pub fn stream_ids(&self) -> Vec<StreamId> {
        let mut ids: Vec<StreamId> = self.stream.into_iter().collect();
        for w in self.iter() {
            if let Some(id) = w.stream
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
        ids
    }

    /// Downcast a `gui` custom value.
    pub fn from_value(value: &Value) -> Option<&GuiApp> {
        value
            .as_custom_value()
            .ok()
            .and_then(|custom| custom.as_any().downcast_ref::<GuiApp>())
    }

    /// Like [`GuiApp::from_value`], but an error for anything else.
    pub fn expect_value(value: &Value) -> Result<GuiApp, ShellError> {
        Self::from_value(value).cloned().ok_or_else(|| {
            ShellError::Generic(
                GenericError::new(
                    "Expected a gui value",
                    format!("got {}", value.get_type()),
                    value.span(),
                )
                .with_help(
                    "build one with a gui command, e.g. (gui button OK {|| {action: quit} })",
                ),
            )
        })
    }

    pub fn into_value(self, span: Span) -> Value {
        Value::custom(Box::new(self), span)
    }

    pub fn into_pipeline(self, span: Span) -> PipelineData {
        PipelineData::value(self.into_value(span), None)
    }

    pub fn push(&mut self, widget: Widget) {
        self.widgets.push(widget);
    }

    /// Every widget in preorder (a container before its children).
    pub fn iter(&self) -> Vec<&Widget> {
        let mut out = Vec::new();
        for w in &self.widgets {
            w.for_each(&mut |w| out.push(w));
        }
        out
    }

    pub fn widget(&self, id: &str) -> Option<&Widget> {
        self.iter().into_iter().find(|w| w.id == id)
    }

    /// Ids of every ancestor of each widget, nearest last.
    pub fn ancestors(&self) -> HashMap<String, Vec<String>> {
        fn walk(w: &Widget, path: &mut Vec<String>, out: &mut HashMap<String, Vec<String>>) {
            out.insert(w.id.clone(), path.clone());
            path.push(w.id.clone());
            for c in &w.children {
                walk(c, path, out);
            }
            path.pop();
        }
        let mut out = HashMap::new();
        let mut path = Vec::new();
        for w in &self.widgets {
            walk(w, &mut path, &mut out);
        }
        out
    }

    /// The id for a new widget: `requested` if given and unused, else the
    /// first free `{prefix}-{n}`. The bool says whether it was generated.
    pub fn next_id(
        &self,
        prefix: &str,
        requested: Option<String>,
        span: Span,
    ) -> Result<(String, bool), ShellError> {
        if let Some(id) = requested {
            if id.is_empty() {
                return Err(ShellError::Generic(GenericError::new(
                    "Empty widget id",
                    "--id needs at least one character",
                    span,
                )));
            }
            if self.widget(&id).is_some() {
                return Err(duplicate_id(&id, span));
            }
            return Ok((id, false));
        }
        Ok((free_id(prefix, |id| self.widget(id).is_none()), true))
    }

    /// Merge separately built child apps under a container.
    ///
    /// Each child is built in its own subexpression, so `[(gui table)
    /// (gui table)]` arrives as two `table-0`. Generated ids that collide
    /// with this tree or an earlier child are renumbered, and `--from`
    /// references inside that child follow the rename. An explicit `--id`
    /// that collides is an error.
    ///
    /// Data piped into a child (`(ls | gui table)`) is bound to that child's
    /// root widgets that have no data or source of their own. Binds from
    /// children move up to the parent app, and so does a child's panel.
    pub fn adopt_children(
        &mut self,
        children: Vec<GuiApp>,
        container_id: &str,
        span: Span,
    ) -> Result<Vec<Widget>, ShellError> {
        let mut taken: HashSet<String> = self.iter().iter().map(|w| w.id.clone()).collect();
        taken.insert(container_id.to_string());
        let mut out = Vec::new();
        for child in children {
            let own: HashSet<String> = child.iter().iter().map(|w| w.id.clone()).collect();
            let mut renamed: HashMap<String, String> = HashMap::new();
            let mut widgets = child.widgets;
            for root in &mut widgets {
                let mut err = None;
                root.for_each_mut(&mut |w| {
                    if err.is_some() {
                        return;
                    }
                    if taken.contains(&w.id) {
                        if !w.auto_id {
                            err = Some(duplicate_id(&w.id, span));
                            return;
                        }
                        let fresh = free_id(w.kind.type_name(), |id| {
                            !taken.contains(id) && !own.contains(id)
                        });
                        renamed.insert(std::mem::replace(&mut w.id, fresh.clone()), fresh);
                    }
                    taken.insert(w.id.clone());
                });
                if let Some(err) = err {
                    return Err(err);
                }
            }
            for root in &mut widgets {
                root.for_each_mut(&mut |w| {
                    if let Some(from) = &w.from
                        && let Some(new) = renamed.get(from)
                    {
                        w.from = Some(new.clone());
                    }
                    if let Kind::Search(opts) = &mut w.kind
                        && let Some(targets) = &mut opts.targets
                    {
                        for t in targets.iter_mut() {
                            if let Some(new) = renamed.get(t) {
                                *t = new.clone();
                            }
                        }
                    }
                });
            }
            if !child.data.is_nothing() {
                let mut bound = false;
                for root in &mut widgets {
                    if root.data.is_none() && root.source.is_none() && root.from.is_none() {
                        root.set_data(child.data.clone(), child.path_columns.clone());
                        root.stream = child.stream;
                        bound = true;
                    }
                }
                if !bound {
                    return Err(ShellError::Generic(
                        GenericError::new(
                            "Piped data has nowhere to go",
                            "every widget in this child already has its own data or source",
                            span,
                        )
                        .with_help("drop the pipe into the child, or its --data / --from"),
                    ));
                }
            }
            self.binds.extend(child.binds);
            if child.panel.is_some() {
                self.panel = child.panel;
            }
            out.extend(widgets);
        }
        Ok(out)
    }

    /// Check what can only be checked once the tree is complete: every
    /// `--from` and `gui search --for` names a widget, and no widget
    /// follows itself through a chain of `--from`.
    pub fn validate(&self, span: Span) -> Result<(), ShellError> {
        let widgets = self.iter();
        let ids: HashSet<&str> = widgets.iter().map(|w| w.id.as_str()).collect();
        let unknown = |what: &str, id: &str| {
            ShellError::Generic(
                GenericError::new(
                    format!("Unknown widget in {what}"),
                    format!("no widget has the id '{id}'"),
                    span,
                )
                .with_help(format!(
                    "the ids are: {}",
                    widgets
                        .iter()
                        .map(|w| w.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            )
        };
        let from: HashMap<&str, &str> = widgets
            .iter()
            .filter_map(|w| w.from.as_deref().map(|f| (w.id.as_str(), f)))
            .collect();
        for w in &widgets {
            if let Some(f) = &w.from
                && !ids.contains(f.as_str())
            {
                return Err(unknown("--from", f));
            }
            if let Kind::Search(opts) = &w.kind {
                for t in opts.targets.iter().flatten() {
                    if !ids.contains(t.as_str()) {
                        return Err(unknown("gui search --for", t));
                    }
                }
            }
            // Follow the chain; coming back to `w` is a cycle.
            let mut seen = HashSet::new();
            let mut at = w.id.as_str();
            while let Some(next) = from.get(at) {
                if !seen.insert(*next) {
                    break;
                }
                if *next == w.id {
                    return Err(ShellError::Generic(
                        GenericError::new(
                            "Widgets follow each other in a loop",
                            format!("'{}' ends up following itself through --from", w.id),
                            span,
                        )
                        .with_help("make one widget in the loop show its own data instead"),
                    ));
                }
                at = next;
            }
        }
        Ok(())
    }

    /// The `gui` value as plain data: what `to nuon` and `gui debug` show.
    pub fn base_value(&self, span: Span) -> Value {
        let mut rec = Record::new();
        rec.push(
            "widgets",
            Value::list(
                self.widgets
                    .iter()
                    .map(|w| widget_record(w, span))
                    .collect(),
                span,
            ),
        );
        rec.push("data", self.data.clone());
        rec.push(
            "binds",
            Value::list(
                self.binds
                    .iter()
                    .map(|b| Value::string(b.chord.clone(), span))
                    .collect(),
                span,
            ),
        );
        Value::record(rec, span)
    }
}

/// One widget as a record: `{id, kind, children}` plus `from` when set.
pub fn widget_record(w: &Widget, span: Span) -> Value {
    let mut rec = Record::new();
    rec.push("id", Value::string(w.id.clone(), span));
    rec.push("kind", Value::string(w.kind.type_name(), span));
    if let Some(from) = &w.from {
        rec.push("from", Value::string(from.clone(), span));
    }
    if !w.children.is_empty() {
        rec.push(
            "children",
            Value::list(
                w.children.iter().map(|c| widget_record(c, span)).collect(),
                span,
            ),
        );
    }
    Value::record(rec, span)
}

fn duplicate_id(id: &str, span: Span) -> ShellError {
    ShellError::Generic(
        GenericError::new(
            "Duplicate widget id",
            format!("another widget already has the id '{id}'"),
            span,
        )
        .with_help("give each widget its own --id"),
    )
}

/// First `{prefix}-{n}` for which `free` says yes.
fn free_id(prefix: &str, free: impl Fn(&str) -> bool) -> String {
    (0..)
        .map(|n| format!("{prefix}-{n}"))
        .find(|id| free(id))
        .unwrap_or_else(|| format!("{prefix}-x"))
}

#[typetag::serde]
impl CustomValue for GuiApp {
    fn clone_value(&self, span: Span) -> Value {
        Value::custom(Box::new(self.clone()), span)
    }

    fn type_name(&self) -> String {
        TYPE_NAME.into()
    }

    fn to_base_value(&self, span: Span) -> Result<Value, ShellError> {
        Ok(self.base_value(span))
    }

    /// A value naming kept streams tells the plugin when the engine drops
    /// it, so the streams can go (see [`crate::stream`]).
    fn notify_plugin_on_drop(&self) -> bool {
        !self.stream_ids().is_empty()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_mut_any(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::widget::{Kind, LabelOptions, TableOptions};

    fn table(id: &str, auto: bool) -> Widget {
        Widget::new(id.into(), auto, Kind::Table(TableOptions::default()))
    }

    #[test]
    fn trimming_drops_the_oldest_an_eighth_at_a_time() {
        let ints = |n: i64| (0..n).map(Value::test_int).collect::<Vec<_>>();
        let mut rows = ints(10);
        assert_eq!(trim_front(&mut rows, 8), 2, "one batch of 1");
        assert_eq!(rows.first(), Some(&Value::test_int(2)));

        let mut rows = ints(20);
        assert_eq!(trim_front(&mut rows, 16), 4, "two batches of 2");
        let mut rows = ints(17);
        assert_eq!(trim_front(&mut rows, 16), 0, "less than a batch over");
    }

    #[test]
    fn generated_ids_count_up() {
        let mut app = GuiApp::new();
        let (id, auto) = app
            .next_id("table", None, Span::test_data())
            .ok()
            .unwrap_or_default();
        assert_eq!((id.as_str(), auto), ("table-0", true));
        app.push(table(&id, true));
        let (id, _) = app
            .next_id("table", None, Span::test_data())
            .ok()
            .unwrap_or_default();
        assert_eq!(id, "table-1");
    }

    #[test]
    fn colliding_children_are_renumbered_and_from_follows() {
        let mut first = GuiApp::new();
        first.push(table("table-0", true));
        let mut second = GuiApp::new();
        second.push(table("table-0", true));
        let mut label = Widget::new("label-0".into(), true, Kind::Label(LabelOptions::default()));
        label.from = Some("table-0".into());
        second.push(label);
        let mut parent = GuiApp::new();
        let kids = parent
            .adopt_children(vec![first, second], "split-0", Span::test_data())
            .unwrap_or_default();
        let ids: Vec<&str> = kids.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, ["table-0", "table-1", "label-0"]);
        assert_eq!(kids[2].from.as_deref(), Some("table-1"));
    }

    #[test]
    fn explicit_duplicate_id_is_an_error() {
        let mut first = GuiApp::new();
        first.push(table("files", false));
        let mut second = GuiApp::new();
        second.push(table("files", false));
        let mut parent = GuiApp::new();
        assert!(
            parent
                .adopt_children(vec![first, second], "row-0", Span::test_data())
                .is_err()
        );
    }

    #[test]
    fn piped_child_data_binds_to_its_roots() {
        let mut child = GuiApp::new();
        child.push(table("table-0", true));
        child.data = Value::test_list(vec![Value::test_int(1)]);
        let mut parent = GuiApp::new();
        let kids = parent
            .adopt_children(vec![child], "row-0", Span::test_data())
            .unwrap_or_default();
        assert!(kids[0].data.is_some());
    }

    #[test]
    fn piped_child_data_keeps_its_path_columns_on_its_roots() {
        let mut child = GuiApp::new();
        child.push(table("table-0", true));
        child.data = Value::test_list(vec![Value::test_int(1)]);
        child.path_columns = vec!["name".into()];
        let mut parent = GuiApp::new();
        let kids = parent
            .adopt_children(vec![child], "row-0", Span::test_data())
            .unwrap_or_default();
        assert_eq!(kids[0].path_columns(), ["name"]);
        assert!(
            parent.path_columns.is_empty(),
            "the parent's own data has no metadata"
        );
    }
}
