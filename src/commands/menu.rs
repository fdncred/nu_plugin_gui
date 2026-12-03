use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::engine::Closure;
use nu_protocol::{Example, LabeledError, PipelineData, ShellError, Signature, SyntaxShape, Value};

use super::{Build, builder};
use crate::GuiPlugin;
use crate::model::Kind;
use crate::model::widget::MenuItem;

/// `gui menu`: a menu bar across the top of the window.
pub struct GuiMenu;

impl PluginCommand for GuiMenu {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui menu"
    }

    fn description(&self) -> &str {
        "Add a menu bar with dropdown menus whose items run hooks."
    }

    fn extra_description(&self) -> &str {
        "Each entry is a record {name, items?, action?, key?}: name is the text, items a list of \
entries for a dropdown (an entry with its own items is a submenu), action the hook an item runs, \
key a chord shown beside the item and bound while the window is open. A '-' string is a separator. \
The menu is drawn inside the window, above the other widgets, on every platform."
    }

    fn signature(&self) -> Signature {
        builder("gui menu").required(
            "items",
            SyntaxShape::List(Box::new(SyntaxShape::Any)),
            "Menu bar entries: {name, items?, action?, key?} records.",
        )
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "ls | gui menu [{name: File, items: [{name: Reload, key: cmd-r, action: {|| ls }} '-' {name: Quit, key: cmd-q, action: {|| {action: quit} }}]}] | gui table | gui run",
                description: "A File menu with Reload and Quit.",
                result: None,
            },
            Example {
                example: "(gui menu [{name: File, items: [{name: Quit, action: {|| {action: quit} }}]}] | gui debug --events [{menu: menu-0, path: [File Quit]}]).action",
                description: "Pick a menu item without a window.",
                result: Some(Value::test_string("quit")),
            },
        ]
    }

    fn run(
        &self,
        _plugin: &GuiPlugin,
        engine: &EngineInterface,
        call: &EvaluatedCall,
        input: PipelineData,
    ) -> Result<PipelineData, LabeledError> {
        let list: Vec<Value> = call.req(0)?;
        let items = list.iter().map(menu_item).collect::<Result<Vec<_>, _>>()?;
        Build::new(call, input, "menu", Kind::Menu { items })?.finish(engine)
    }
}

/// One `{name, items?, action?, key?}` entry; `'-'` is a separator.
fn menu_item(value: &Value) -> Result<MenuItem, ShellError> {
    let span = value.span();
    let bad = |msg: &str| ShellError::CantConvert {
        to_type: "menu item".into(),
        from_type: value.get_type().to_string(),
        span,
        help: Some(msg.into()),
    };
    match value {
        Value::String { val, .. } => Ok(MenuItem {
            name: val.clone(),
            key: None,
            action: None,
            items: Vec::new(),
        }),
        Value::Record { val, .. } => {
            let name = val
                .get("name")
                .ok_or_else(|| bad("a menu entry needs a name"))?
                .coerce_string()?;
            let items = match val.get("items") {
                Some(Value::List { vals, .. }) => {
                    vals.iter().map(menu_item).collect::<Result<_, _>>()?
                }
                Some(_) => return Err(bad("items must be a list")),
                None => Vec::new(),
            };
            let action = match val.get("action") {
                Some(Value::Closure { val, .. }) => Some(Closure::clone(val)),
                Some(Value::Nothing { .. }) | None => None,
                Some(_) => return Err(bad("action must be a closure")),
            };
            let key = val.get("key").map(|k| k.coerce_string()).transpose()?;
            Ok(MenuItem {
                name,
                key,
                action,
                items,
            })
        }
        _ => Err(bad("use {name, items?, action?, key?} records")),
    }
}
