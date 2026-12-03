use std::path::PathBuf;
use std::time::Duration;

use nu_plugin::{EngineInterface, EvaluatedCall, PluginCommand};
use nu_protocol::{
    Category, Example, LabeledError, PipelineData, Signature, SyntaxShape, Type, Value,
};

use super::closure_arg;
use crate::GuiPlugin;
use crate::model::ls_colors::FileColors;
use crate::model::saved::SavedSettings;
use crate::model::session::normalize_chord;
use crate::model::theme::ThemeChoice;
use crate::model::type_colors::TypeColors;
use crate::model::widget::TableOptions;
use crate::model::{GuiApp, Kind, Session, Widget, gui_type};
use crate::runtime::{self, WindowSettings};
use crate::stream::Readers;
use crate::term::Terminal;
use crate::ui::theme_colors::ThemeColors;

/// Default base font size in pixels.
pub const DEFAULT_FONT_SIZE: f32 = 16.0;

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
Enter on a row or textbox) submitted, quit when a hook quit or the window was closed. Esc, Cmd-W \
(Ctrl-W on Linux and Windows) or Ctrl-C in the shell closes the window. Plain data piped in is shown in a table.

The settings button at the right of the status bar, or Cmd-, (Ctrl-, on Linux and Windows), opens the \
window's settings: the theme, the font size, the text and code fonts, whether --refresh runs, and the \
button itself. What you pick there, all but the refresh switch, is saved in nu_plugin_gui.json in \
Nushell's config directory, and later windows start with it. $env.config.plugins.gui sets what you \
haven't picked: .theme (light, dark or system), .font_size, .font, .mono_font, .settings_button, \
.inspector_key and .colors (theme colors). The flags override both for one window.

F12 docks an inspector at the right of the window that shows everything the window knows about the \
widget under the pointer: its options, data, value, hooks and control, and the events it got. \
Alt-click a widget to pin the inspector to it; F12 again closes it.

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
                "Base font size in pixels (default 16).",
                None,
            )
            .switch(
                "no-settings-button",
                "Hide the settings button; Cmd-, (Ctrl-, on Linux and Windows) still opens the settings.",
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
        let (session, readers) = new_session(engine, call, input, refresh_hook)?;
        // What the settings dialog saved wins over the config; flags win
        // over both.
        let xdg_config_home = engine
            .get_env_var("XDG_CONFIG_HOME")?
            .and_then(|v| v.into_string().ok());
        let saved_path = SavedSettings::file(xdg_config_home.as_deref());
        let saved = match &saved_path {
            Some(path) => SavedSettings::load(path).map_err(|err| {
                LabeledError::new("Can't read the saved gui settings")
                    .with_label(err.to_string(), span)
                    .with_help(format!("delete {} to start over", path.display()))
            })?,
            None => SavedSettings::default(),
        };
        let config = PluginSettings::read(engine)?.with_saved(&saved);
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
            Some(name) => ThemeChoice::parse(&name).ok_or_else(|| {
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
            font: config.font,
            mono_font: config.mono_font,
            saved: saved_path,
            refresh,
            settings_button: config.settings_button && !call.has_flag("no-settings-button")?,
            snapshot,
            inspector_key: config.inspector_key,
            colors: config.colors,
        };
        let result = runtime::run_window(engine, session, readers, settings, terminal, span)?;
        Ok(PipelineData::value(result, None))
    }
}

/// Build the session `gui run` and `gui debug` drive: the piped `gui`
/// value (plain data becomes one table), checked, with the shell's config
/// and current directory, and start reading the streams piped into it.
pub fn new_session(
    engine: &EngineInterface,
    call: &EvaluatedCall,
    input: PipelineData,
    refresh: Option<nu_protocol::engine::Closure>,
) -> Result<(Session, Readers), LabeledError> {
    let span = call.head;
    let (mut app, direct) = GuiApp::from_input(input, false, span)?;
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
    // `$env.config` is read as a plain value, which decodes whatever
    // version the shell is. Asking the engine for its `Config` is fatal to
    // the plugin connection when the shell is a newer nushell than this
    // plugin's crates: it fails to decode and the engine interface hangs up.
    let shell_config = engine.get_env_var("config").ok().flatten();
    let config = std::sync::Arc::new(shell_config.as_ref().map(formats).unwrap_or_default());
    let readers = Readers::open(&app, direct);
    let mut session = Session::new(app, cwd.clone(), config, refresh);
    let section = |name: &str| {
        shell_config
            .as_ref()
            .and_then(|c| c.as_record().ok()?.get(name)?.as_record().ok())
    };
    let use_ls_colors = section("ls")
        .and_then(|ls| ls.get("use_ls_colors")?.as_bool().ok())
        .unwrap_or(true);
    let file_colors = use_ls_colors.then(|| {
        let ls_colors = engine
            .get_env_var("LS_COLORS")
            .ok()
            .flatten()
            .and_then(|v| v.into_string().ok());
        FileColors::new(ls_colors, cwd)
    });
    session.set_colors(file_colors, TypeColors::new(section("color_config")));
    Ok((session, readers))
}

/// The parts of the shell's `$env.config` that shape how values print:
/// date formats and file size units. The rest stays at
/// the defaults, so settings a newer nushell added can't get in the way.
///
/// # Arguments
///
/// * `shell_config` - `$env.config` as a plain value
///
/// # Returns
///
/// The default config with those settings taken from `shell_config`. A
/// setting this plugin's crates can't read keeps its default.
fn formats(shell_config: &Value) -> nu_protocol::Config {
    let mut config = nu_protocol::Config::default();
    let Ok(rec) = shell_config.as_record() else {
        return config;
    };
    let picked: nu_protocol::Record = ["datetime_format", "filesize"]
        .into_iter()
        .filter_map(|key| Some((key.to_string(), rec.get(key)?.clone())))
        .collect();
    let defaults = config.clone();
    // Settings with errors are skipped and the rest applied; the errors
    // only say which were skipped.
    let _ = config.update_from_value(&defaults, &Value::record(picked, shell_config.span()));
    config
}

/// `$env.config.plugins.gui`: `{theme: light|dark|system, font_size: 16,
/// font: name, mono_font: name, settings_button: true, inspector_key: f12,
/// colors: {...}}`.
#[derive(Debug, Clone, PartialEq)]
struct PluginSettings {
    theme: ThemeChoice,
    font_size: f32,
    font: Option<String>,
    mono_font: Option<String>,
    settings_button: bool,
    inspector_key: String,
    colors: ThemeColors,
}

impl Default for PluginSettings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            font_size: DEFAULT_FONT_SIZE,
            font: None,
            mono_font: None,
            settings_button: true,
            inspector_key: DEFAULT_INSPECTOR_KEY.into(),
            colors: ThemeColors::default(),
        }
    }
}

/// The key that opens the inspector unless the config names another.
const DEFAULT_INSPECTOR_KEY: &str = "f12";

impl PluginSettings {
    fn read(engine: &EngineInterface) -> Result<Self, LabeledError> {
        match engine.get_plugin_config()? {
            Some(Value::Record { val, .. }) => Self::from_record(&val),
            _ => Ok(Self::default()),
        }
    }

    /// The settings in `val`, the rest at their defaults.
    ///
    /// # Errors
    ///
    /// Names the first setting that can't be used, at its place in the
    /// config.
    fn from_record(val: &nu_protocol::Record) -> Result<Self, LabeledError> {
        let mut out = Self::default();
        if let Some(v) = val.get("theme") {
            out.theme = v
                .as_str()
                .ok()
                .and_then(ThemeChoice::parse)
                .ok_or_else(|| {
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
        for (key, font) in [("font", &mut out.font), ("mono_font", &mut out.mono_font)] {
            if let Some(v) = val.get(key) {
                *font = Some(v.as_str().map(str::to_owned).map_err(|_| {
                    LabeledError::new(format!("Invalid $env.config.plugins.gui.{key}"))
                        .with_label("use a font name", v.span())
                })?);
            }
        }
        if let Some(v) = val.get("settings_button") {
            out.settings_button = v.as_bool().map_err(|_| {
                LabeledError::new("Invalid $env.config.plugins.gui.settings_button")
                    .with_label("use true or false", v.span())
            })?;
        }
        if let Some(v) = val.get("inspector_key") {
            out.inspector_key = v
                .as_str()
                .ok()
                .map(normalize_chord)
                .filter(|key| crate::ui::parse_chord(key).is_some())
                .ok_or_else(|| {
                    LabeledError::new("Invalid $env.config.plugins.gui.inspector_key").with_label(
                        "use a key as gui bind takes it, like f12 or ctrl-i",
                        v.span(),
                    )
                })?;
        }
        if let Some(v) = val.get("colors") {
            out.colors = ThemeColors::from_value(v).map_err(|err| {
                LabeledError::new("Invalid $env.config.plugins.gui.colors")
                    .with_label(err.to_string(), err.span())
                    .with_help(
                        "name colors as gpui-component's theme files do: background, \
                         foreground, border, primary.background, table.active.background, ...",
                    )
            })?;
        }
        Ok(out)
    }

    /// These settings with what the settings dialog saved in their place.
    fn with_saved(mut self, saved: &SavedSettings) -> Self {
        if let Some(theme) = saved.theme() {
            self.theme = theme;
        }
        if let Some(size) = saved.font_size() {
            self.font_size = size;
        }
        if let Some(font) = saved.font() {
            self.font = Some(font.to_owned());
        }
        if let Some(font) = saved.mono_font() {
            self.mono_font = Some(font.to_owned());
        }
        if let Some(shown) = saved.settings_button() {
            self.settings_button = shown;
        }
        self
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

#[cfg(test)]
mod tests {
    use nu_protocol::{Record, Value};

    use super::{PluginSettings, formats};
    use crate::model::saved::SavedSettings;
    use crate::model::text;
    use crate::model::theme::ThemeChoice;

    #[test]
    fn values_print_in_the_shells_formats() {
        let mut datetime = Record::new();
        datetime.push("table", Value::test_string("%Y"));
        let mut filesize = Record::new();
        filesize.push("unit", Value::test_string("B"));
        let mut shell = Record::new();
        shell.push("datetime_format", Value::test_record(datetime));
        shell.push("filesize", Value::test_record(filesize));
        shell.push("a_setting_from_a_newer_nushell", Value::test_int(1));
        let config = formats(&Value::test_record(shell));

        let date = Value::test_date("2024-03-04T05:06:07Z".parse().expect("date"));
        assert_eq!(text::cell_text(&date, &config), "2024");
        let size = Value::test_filesize(2048);
        assert_eq!(text::cell_text(&size, &config), "2,048 B");
    }

    #[test]
    fn the_inspector_key_is_read_as_gui_bind_reads_keys() {
        let mut config = Record::new();
        config.push("inspector_key", Value::test_string("Ctrl+I"));
        let settings = PluginSettings::from_record(&config).expect("a key");
        assert_eq!(settings.inspector_key, "ctrl-i");
        assert_eq!(PluginSettings::default().inspector_key, "f12");

        let mut bad = Record::new();
        bad.push("inspector_key", Value::test_string("j-k"));
        assert!(PluginSettings::from_record(&bad).is_err());
    }

    #[test]
    fn theme_colors_are_checked_when_read() {
        let mut colors = Record::new();
        colors.push("background", Value::test_string("#101010"));
        let mut config = Record::new();
        config.push("colors", Value::test_record(colors));
        assert!(PluginSettings::from_record(&config).is_ok());

        let mut wrong = Record::new();
        wrong.push("backdrop", Value::test_string("#101010"));
        let mut config = Record::new();
        config.push("colors", Value::test_record(wrong));
        let err = PluginSettings::from_record(&config).expect_err("unknown name");
        assert!(err.to_string().contains("colors"), "{err}");
    }

    #[test]
    fn saved_picks_win_over_the_config() {
        let config = PluginSettings {
            theme: ThemeChoice::Light,
            font_size: 14.0,
            font: Some("Config Sans".into()),
            mono_font: Some("Config Mono".into()),
            ..PluginSettings::default()
        };
        let saved: SavedSettings = serde_json::from_str(
            r#"{"font_size": 20, "font": "Picked", "settings_button": false}"#,
        )
        .expect("saved settings");
        let look = config.with_saved(&saved);
        assert_eq!(look.font_size, 20.0);
        assert_eq!(look.font.as_deref(), Some("Picked"));
        assert_eq!(
            look.mono_font.as_deref(),
            Some("Config Mono"),
            "never picked"
        );
        assert_eq!(look.theme, ThemeChoice::Light, "never picked");
        assert!(!look.settings_button);
    }
}
