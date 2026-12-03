//! Tree nodes for `gui tree`: built from nested data or a directory walk.

use std::path::Path;

use nu_protocol::{Config, Record, Span, Value};

use super::text;

/// Most nodes a directory walk reads. A bigger tree is cut here.
pub const MAX_WALK_NODES: usize = 10_000;

/// One node. `path` is unique and identifies the node to the view.
#[derive(Debug, Clone)]
pub struct TreeNode {
    /// Cell path for data (`a.b.0`), file path for a walk.
    pub path: String,
    pub label: String,
    /// The data under this node, or `{name, type, size}` for a file.
    pub value: Value,
    value_at: Option<usize>,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    /// Where the label shows a value (`key: value`): the byte it starts at.
    /// The value is [`TreeNode::shown`].
    pub fn value_at(&self) -> Option<usize> {
        self.value_at
    }

    /// The value the label shows from [`TreeNode::value_at`].
    ///
    /// # Returns
    ///
    /// The node's own value, or a record's first column for a row of a list
    /// of records; `None` when the label shows no value.
    pub fn shown(&self) -> Option<&Value> {
        self.value_at?;
        match &self.value {
            Value::Record { val, .. } => val.values().next(),
            other => Some(other),
        }
    }

    /// This node or a descendant with `path`.
    pub fn find(&self, path: &str) -> Option<&TreeNode> {
        if self.path == path {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(path))
    }
}

/// A tree as a search leaves it: the nodes to show and the folders to open
/// so the matches inside them show.
#[derive(Debug, Clone, Default)]
pub struct Filtered {
    pub nodes: Vec<TreeNode>,
    /// Paths of the nodes kept only because something under them matched.
    pub open: Vec<String>,
}

/// Keep the nodes `matches` accepts, each with everything under it, and the
/// nodes that lead to them.
///
/// # Arguments
///
/// * `nodes` - the whole tree
/// * `matches` - whether a node matches the search
///
/// # Returns
///
/// The kept nodes, and the paths of the ones kept only for a match below
/// them, which the view opens.
pub fn filter(nodes: Vec<TreeNode>, matches: &impl Fn(&TreeNode) -> bool) -> Filtered {
    fn keep(
        nodes: Vec<TreeNode>,
        matches: &impl Fn(&TreeNode) -> bool,
        open: &mut Vec<String>,
    ) -> Vec<TreeNode> {
        nodes
            .into_iter()
            .filter_map(|mut node| {
                if matches(&node) {
                    return Some(node);
                }
                node.children = keep(std::mem::take(&mut node.children), matches, open);
                if node.children.is_empty() {
                    return None;
                }
                open.push(node.path.clone());
                Some(node)
            })
            .collect()
    }
    let mut open = Vec::new();
    let nodes = keep(nodes, matches, &mut open);
    Filtered { nodes, open }
}

/// Nodes for nested data: a record's keys, a list's indexes. Leaves show
/// `key: value`.
pub fn from_value(value: &Value, config: &Config) -> Vec<TreeNode> {
    fn children(value: &Value, prefix: &str, config: &Config) -> Vec<TreeNode> {
        let join = |key: &str| {
            if prefix.is_empty() {
                key.to_string()
            } else {
                format!("{prefix}.{key}")
            }
        };
        let node = |key: String, v: &Value| {
            let path = join(&key);
            let nested = matches!(v, Value::Record { .. } | Value::List { .. });
            let (label, value_at) = if nested {
                (key, None)
            } else {
                let at = key.len() + 2;
                (format!("{key}: {}", text::cell_text(v, config)), Some(at))
            };
            TreeNode {
                label,
                value_at,
                children: children(v, &path, config),
                path,
                value: v.clone(),
            }
        };
        match value {
            Value::Record { val, .. } => val.iter().map(|(k, v)| node(k.clone(), v)).collect(),
            Value::List { vals, .. } => vals
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    // A list of records reads better labelled by its first column.
                    let mut n = node(i.to_string(), v);
                    if let Value::Record { val, .. } = v
                        && let Some((_, first)) = val.iter().next()
                    {
                        let index = i.to_string();
                        n.value_at = Some(index.len() + 2);
                        n.label = format!("{index}: {}", text::cell_text(first, config));
                    }
                    n
                })
                .collect(),
            _ => Vec::new(),
        }
    }
    match value {
        Value::Nothing { .. } => Vec::new(),
        Value::Record { .. } | Value::List { .. } => children(value, "", config),
        other => vec![TreeNode {
            path: "0".into(),
            label: text::cell_text(other, config),
            value: other.clone(),
            value_at: Some(0),
            children: Vec::new(),
        }],
    }
}

/// Nodes for a directory, read recursively: directories first, then files,
/// each sorted by name. Stops after [`MAX_WALK_NODES`] nodes.
pub fn walk(dir: &Path) -> Vec<TreeNode> {
    let mut budget = MAX_WALK_NODES;
    walk_dir(dir, &mut budget)
}

fn walk_dir(dir: &Path, budget: &mut usize) -> Vec<TreeNode> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| {
        (
            !e.file_type().map(|t| t.is_dir()).unwrap_or(false),
            e.file_name(),
        )
    });
    let mut out = Vec::new();
    for e in entries {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let span = Span::unknown();
        let mut rec = Record::new();
        rec.push("name", Value::string(path.to_string_lossy(), span));
        rec.push(
            "type",
            Value::string(if is_dir { "dir" } else { "file" }, span),
        );
        if !is_dir {
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            rec.push("size", Value::filesize(size as i64, span));
        }
        out.push(TreeNode {
            path: path.to_string_lossy().into_owned(),
            label: name,
            value: Value::record(rec, span),
            value_at: None,
            children: if is_dir {
                walk_dir(&path, budget)
            } else {
                Vec::new()
            },
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_data_becomes_paths() {
        let mut inner = Record::new();
        inner.push("b", Value::test_int(1));
        let mut outer = Record::new();
        outer.push("a", Value::test_record(inner));
        outer.push("c", Value::test_list(vec![Value::test_int(3)]));
        let nodes = from_value(&Value::test_record(outer), &Config::default());
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].children[0].path, "a.b");
        assert_eq!(nodes[0].children[0].label, "b: 1");
        assert!(nodes[1].find("c.0").is_some());
    }

    #[test]
    fn a_filter_keeps_matches_and_opens_the_way_to_them() {
        let mut inner = Record::new();
        inner.push("needle", Value::test_int(1));
        inner.push("hay", Value::test_int(2));
        let mut outer = Record::new();
        outer.push("a", Value::test_record(inner));
        outer.push("b", Value::test_int(3));
        let mut found = Record::new();
        found.push("x", Value::test_int(4));
        outer.push("needles", Value::test_record(found));
        let nodes = from_value(&Value::test_record(outer), &Config::default());

        let filtered = filter(nodes, &|n: &TreeNode| n.label.contains("needle"));

        let paths: Vec<&str> = filtered.nodes.iter().map(|n| n.path.as_str()).collect();
        assert_eq!(paths, ["a", "needles"]);
        assert_eq!(filtered.nodes[0].children.len(), 1, "hay is dropped");
        assert_eq!(
            filtered.nodes[1].children.len(),
            1,
            "a match keeps its children"
        );
        assert_eq!(filtered.open, ["a"]);
    }

    #[test]
    fn labels_say_where_their_value_starts() {
        let mut row = Record::new();
        row.push("name", Value::test_string("x"));
        let mut outer = Record::new();
        outer.push("flag", Value::test_bool(true));
        outer.push("rows", Value::test_list(vec![Value::test_record(row)]));
        let nodes = from_value(&Value::test_record(outer), &Config::default());

        let flag = &nodes[0];
        assert_eq!(&flag.label[flag.value_at.expect("leaf")..], "true");
        assert_eq!(flag.shown(), Some(&Value::test_bool(true)));
        assert_eq!(nodes[1].value_at, None, "a list's own label is its key");
        let first_row = &nodes[1].children[0];
        assert_eq!(&first_row.label[first_row.value_at.expect("row")..], "x");
        assert_eq!(first_row.shown(), Some(&Value::test_string("x")));
    }
}
