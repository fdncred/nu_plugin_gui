use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{
    Category, Example, LabeledError, PipelineData, Signature, SyntaxShape, Type, Value,
};

use super::closure_arg;
use std::time::{Duration, Instant};

use super::run::new_session;
use crate::GuiPlugin;
use crate::model::drive;
use crate::model::gui_type;
use crate::runtime;

/// How long `gui debug` reads piped streams before it replays events.
const STREAM_WAIT: Duration = Duration::from_secs(5);

/// `gui debug`: run a GUI without a window.
pub struct GuiDebug;

impl PluginCommand for GuiDebug {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui debug"
    }

    fn description(&self) -> &str {
        "Run a composed GUI without opening a window: replay events and return the resulting state."
    }

    fn extra_description(&self) -> &str {
        "Hooks and source closures run exactly as in `gui run`. The result is the state record \
`gui run` would return, plus widgets (each with what it shows), notices (toasts hooks asked for), \
dialogs, question (a question a hook asked that awaits an answer), closed (whether a hook or \
event closed the window) and live (whether a piped stream was still producing). Piped streams \
are read until they end, for up to 5 seconds, before the events; each keeps its newest 100,000 \
rows, as in `gui run`. Events are records: {click: id}, {change: id, value: v}, {submit: id}, \
{select: id, index: n}, {select: id, path: 'a.b'}, {check: id, index: n}, \
{sort: id, column: c, descending?: bool} (column null unsorts), {page: tab-id, index: n}, \
{focus: id}, {key: 'cmd-s'}, {menu: id, path: [File Save]}, {refresh: true}, \
{confirm: bool} (OK or Cancel on the question), {close: true}. Events after the window closes \
are ignored."
    }

    fn signature(&self) -> Signature {
        Signature::build("gui debug")
            .category(Category::Viewers)
            .optional(
                "hook",
                SyntaxShape::Closure(Some(vec![SyntaxShape::Any])),
                "The `gui run` refresh hook, run by {refresh: true} events.",
            )
            .named(
                "events",
                SyntaxShape::List(Box::new(SyntaxShape::Any)),
                "Events to replay, in order.",
                Some('e'),
            )
            .input_output_types(vec![
                (gui_type(), Type::record()),
                (Type::Any, Type::record()),
            ])
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "(gui textbox --id name | gui debug --events [{change: name, value: nu}]).values.name",
                description: "Type into a textbox.",
                result: Some(Value::test_string("nu")),
            },
            Example {
                example: "(gui button Go {|| {action: submit, selected: 42} } | gui debug --events [{click: button-0}]).selected",
                description: "Press a button whose hook submits.",
                result: Some(Value::test_int(42)),
            },
            Example {
                example: "ls | gui split [(gui table) (gui preview)] | gui debug | get widgets.0.children",
                description: "See what each widget shows.",
                result: None,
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
        let span = call.head;
        let refresh = closure_arg(call, 0)?;
        let (mut session, mut readers) = new_session(engine, call, input, refresh)?;
        let mut eval = |closure: &nu_protocol::engine::Closure, input: Value| {
            // The session shows an error as its message.
            runtime::eval(engine, closure.clone(), input, span).map_err(|err| err.to_string())
        };
        let mut effects = session.start();
        let until = Instant::now() + STREAM_WAIT;
        while readers.is_live() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            readers.poll(left, |owners, rows| {
                effects.extend(session.append_rows(owners, rows));
            });
        }
        drive::drain(&mut session, effects, &mut eval, span)?;
        let events: Vec<Value> = call.get_flag("events")?.unwrap_or_default();
        for event in &events {
            if session.is_finished() {
                break;
            }
            let event = drive::parse_event(&session, event)?;
            let effects = session.handle(event);
            drive::drain(&mut session, effects, &mut eval, span)?;
        }
        let mut record = drive::debug_record(&session);
        if let Value::Record { val, .. } = &mut record {
            val.to_mut()
                .push("live", Value::bool(readers.is_live(), span));
        }
        Ok(PipelineData::value(record, None))
    }
}
