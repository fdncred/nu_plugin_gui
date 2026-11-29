use std::path::PathBuf;
use std::time::Duration;

use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{
    Category, Example, LabeledError, PipelineData, Signature, SyntaxShape, Type, Value,
};

use super::closure_arg;
use crate::GuiPlugin;
use crate::model::ls_colors::FileColors;
use crate::model::type_colors::TypeColors;
use crate::model::widget::TableOptions;
use crate::model::{GuiApp, Kind, Session, Widget, gui_type};
use crate::runtime::{self, ThemeChoice, WindowSettings};
use crate::term::Terminal;

/// Default base font size in pixels.
pub const DEFAULT_FONT_SIZE: f32 = 15.0;

/// `gui run`: open the window and wait for it to close.
pub struct GuiRun;

impl PluginCommand for GuiRun {
    type Plugin = GuiPlugin;

    fn name(&self) -> &str {
        "gui run"
    }

    fn description(&self) -> &str {
        "Open a window for a composed GUI and wait until it closes; return its final state."
    }

    fn extra_description(&self) -> &str {
        "The result is {action, focused, selected, values, ...}: action is submit when a hook (or \
Enter on a row or textbox) submitted, quit when a hook quit or the window was closed. Ctrl-C in the \
shell closes the window. Plain data piped in is shown in a table. The theme and font size default to \
$env.config.plugins.gui.theme (light, dark or system) and .font_size.

With --term the GUI is drawn in the terminal instead, with the kitty graphics protocol or sixel, and \
the terminal's mouse and keys work it; Ctrl-C closes it. A terminal that shows neither, or no GPU to \
draw with, gets a window instead."
    }

    fn signature(&self) -> Signature {
        Signature::build("gui run")
            .category(Category::Viewers)
            .optional(
                "hook",
                SyntaxShape::Closure(Some(vec![SyntaxShape::Any])),
                "Hook run on every --refresh tick; receives the state record.",
            )
            .named(
                "title",
                SyntaxShape::String,
                "Window title (default: a --titlebar label, else 'nu').",
                Some('t'),
            )
            .named(
                "size",
                SyntaxShape::List(Box::new(SyntaxShape::Int)),
                "Window [width height] in pixels.",
                Some('s'),
            )
            .named(
                "refresh",
                SyntaxShape::Duration,
                "How often to run the hook (e.g. 1sec).",
                Some('r'),
            )
            .named("theme", SyntaxShape::String, "light, dark or system.", None)
            .named(
                "font-size",
                SyntaxShape::Number,
                "Base font size in pixels (default 15).",
                None,
            )
            .switch(
                "term",
                "Draw the GUI in the terminal with kitty graphics or sixel; open a window when the terminal can't.",
                None,
            )
            .named(
                "snapshot",
                SyntaxShape::Filepath,
                "Render the window to this PNG once it has drawn, then close it.",
                None,
            )
            .input_output_types(vec![
                (gui_type(), Type::record()),
                (Type::Any, Type::record()),
            ])
    }

    fn examples(&self) -> Vec<Example<'_>> {
        vec![
            Example {
                example: "ls | gui table | gui run | get selected.name",
                description: "Pick a file and get its name.",
                result: None,
            },
            Example {
                example: "ps | gui run",
                description: "Plain data opens in a table.",
                result: None,
            },
            Example {
                example: "ps | gui table --id procs | gui run --refresh 2sec {|| ps }",
                description: "A process list that refreshes every two seconds.",
                result: None,
            },
            Example {
                example: "ls | gui table | gui run --term",
                description: "Draw the GUI in the terminal; click and type there.",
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
        let refresh_hook = closure_arg(call, 0)?;
        let refresh = match call.get_flag::<Value>("refresh")? {
            Some(Value::Duration { val, .. }) if val > 0 => Some(Duration::from_nanos(val as u64)),
            Some(_) => {
                return Err(LabeledError::new("Invalid --refresh")
                    .with_label("needs a positive duration, like 1sec", span));
            }
            None => None,
        };
        if refresh.is_some() && refresh_hook.is_none() {
            return Err(LabeledError::new("--refresh needs a hook")
                .with_label("add a closure: gui run --refresh 1sec {|state| ... }", span));
        }
        let session = new_session(engine, call, input, refresh_hook)?;
        let config = PluginSettings::read(engine)?;
        let size = match call.get_flag::<Vec<i64>>("size")? {
            Some(v) => match v.as_slice() {
                [w, h] if *w > 0 && *h > 0 => Some((*w as f32, *h as f32)),
                _ => {
                    return Err(LabeledError::new("Invalid --size")
                        .with_label("needs [width height], both above zero", span));
                }
            },
            None => None,
        };
        let mut theme = match call.get_flag::<String>("theme")? {
            Some(name) => parse_theme(&name).ok_or_else(|| {
                LabeledError::new("Invalid --theme").with_label("use light, dark or system", span)
            })?,
            None => config.theme,
        };
        let font_size = match call.get_flag::<f64>("font-size")? {
            Some(n) if (6.0..=64.0).contains(&n) => n as f32,
            Some(_) => {
                return Err(LabeledError::new("Invalid --font-size")
                    .with_label("use a size from 6 to 64", span));
            }
            None => config.font_size,
        };
        let title = call
            .get_flag::<String>("title")?
            .or_else(|| session.title.clone())
            .unwrap_or_else(|| "nu".into());
        let snapshot = snapshot_path(call, engine)?;
        // Taken last, once every argument has checked out. A terminal that
        // can't draw images leaves `terminal` empty and a window opens.
        let terminal = if call.has_flag("term")? {
            let token = runtime::next_token();
            Terminal::open(engine, token)
                .ok()
                .map(|terminal| (token, terminal))
        } else {
            None
        };
        if theme == ThemeChoice::System
            && let Some(rgb) = terminal.as_ref().and_then(|(_, t)| t.background())
        {
            theme = theme_for_background(rgb);
        }
        let settings = WindowSettings {
            title,
            size,
            theme,
            font_size,
            refresh,
            snapshot,
        };
        let result = runtime::run_window(engine, session, settings, terminal, span)?;
        Ok(PipelineData::value(result, None))
    }
}

/// Build the session `gui run` and `gui debug` drive: the piped `gui`
/// value (plain data becomes one table), checked, with the shell's config
/// and current directory.
pub fn new_session(
    engine: &EngineInterface,
    call: &EvaluatedCall,
    input: PipelineData,
    refresh: Option<nu_protocol::engine::Closure>,
) -> Result<Session, LabeledError> {
    let span = call.head;
    let mut app = GuiApp::from_input(input, span)?;
    if app.widgets.is_empty() {
        app.push(Widget::new(
            "table-0".into(),
            true,
            Kind::Table(TableOptions::default()),
        ));
    }
    app.validate(span)?;
    let cwd = engine
        .get_current_dir()
        .map(PathBuf::from)
        .or_else(|_| std::env::current_dir())
        .unwrap_or_else(|_| PathBuf::from("."));
    // The config only shapes how values print (dates, file sizes), so the
    // defaults are used. Asking the engine for its config is fatal to the
    // plugin connection when the shell is a newer nushell than this plugin's
    // crates: the config fails to decode and the engine interface hangs up.
    let config = std::sync::Arc::new(nu_protocol::Config::default());
    let path_columns = app.path_columns.clone();
    let mut session = Session::new(app, cwd.clone(), config, refresh);
    // The colors come from `$env.config` read as a plain value, which decodes
    // whatever version the shell is.
    let shell_config = engine.get_env_var("config").ok().flatten();
    let section = |name: &str| {
        shell_config
            .as_ref()
            .and_then(|c| c.as_record().ok()?.get(name)?.as_record().ok())
    };
    let use_ls_colors = section("ls")
        .and_then(|ls| ls.get("use_ls_colors")?.as_bool().ok())
        .unwrap_or(true);
    session.file_colors = use_ls_colors.then(|| {
        let ls_colors = engine
            .get_env_var("LS_COLORS")
            .ok()
            .flatten()
            .and_then(|v| v.into_string().ok());
        FileColors::new(ls_colors, cwd, path_columns)
    });
    session.type_colors = std::sync::Arc::new(TypeColors::new(section("color_config")));
    Ok(session)
}

fn parse_theme(name: &str) -> Option<ThemeChoice> {
    match name.to_ascii_lowercase().as_str() {
        "light" => Some(ThemeChoice::Light),
        "dark" => Some(ThemeChoice::Dark),
        "system" | "auto" => Some(ThemeChoice::System),
        _ => None,
    }
}

/// `$env.config.plugins.gui`: `{theme: light|dark|system, font_size: 15}`.
struct PluginSettings {
    theme: ThemeChoice,
    font_size: f32,
}

impl PluginSettings {
    fn read(engine: &EngineInterface) -> Result<Self, LabeledError> {
        let mut out = Self {
            theme: ThemeChoice::System,
            font_size: DEFAULT_FONT_SIZE,
        };
        let Some(Value::Record { val, .. }) = engine.get_plugin_config()? else {
            return Ok(out);
        };
        if let Some(v) = val.get("theme") {
            out.theme = v.as_str().ok().and_then(parse_theme).ok_or_else(|| {
                LabeledError::new("Invalid $env.config.plugins.gui.theme")
                    .with_label("use light, dark or system", v.span())
            })?;
        }
        if let Some(v) = val.get("font_size") {
            let n = v.as_float().unwrap_or(0.0);
            if !(6.0..=64.0).contains(&n) {
                return Err(
                    LabeledError::new("Invalid $env.config.plugins.gui.font_size")
                        .with_label("use a size from 6 to 64", v.span()),
                );
            }
            out.font_size = n as f32;
        }
        Ok(out)
    }
}

/// A theme that matches a terminal's background: dark on a dark one.
fn theme_for_background([r, g, b]: [u8; 3]) -> ThemeChoice {
    let luma = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    if luma < 128.0 {
        ThemeChoice::Dark
    } else {
        ThemeChoice::Light
    }
}

fn snapshot_path(
    call: &EvaluatedCall,
    engine: &EngineInterface,
) -> Result<Option<PathBuf>, LabeledError> {
    let Some(path) = call.get_flag::<String>("snapshot")? else {
        return Ok(None);
    };
    let cwd = engine.get_current_dir().map(PathBuf::from)?;
    Ok(Some(crate::model::text::resolve_path(&cwd, &path)))
}
