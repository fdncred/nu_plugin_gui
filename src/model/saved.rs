//! What the user picked in a window's settings dialog, saved so later
//! windows start with it. The file sits in Nushell's config directory and
//! holds only what was picked; `$env.config.plugins.gui` fills in the rest,
//! and `gui run` flags override both for one window.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::theme::ThemeChoice;

/// The file's name in Nushell's config directory.
pub const FILE_NAME: &str = "nu_plugin_gui.json";

/// Why the saved settings couldn't be read or written.
#[derive(Debug, thiserror::Error)]
pub enum SavedError {
    #[error("can't read {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{path} isn't valid settings: {source}")]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("can't save {path}: {source}")]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
}

/// One setting picked in the dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Theme(ThemeChoice),
    FontSize(f32),
    /// The text font; `None` goes back to the default.
    Font(Option<String>),
    /// The monospace font of previews and logs; `None` goes back to the
    /// default.
    MonoFont(Option<String>),
    SettingsButton(bool),
}

/// The settings picked so far. A setting never picked is `None`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<ThemeChoice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    font_size: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mono_font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    settings_button: Option<bool>,
}

impl SavedSettings {
    /// Where the settings are saved: Nushell's config directory, which is
    /// `$XDG_CONFIG_HOME/nushell` when that is set to an absolute path, as
    /// Nushell has it, else the system's config directory's `nushell`.
    ///
    /// # Arguments
    ///
    /// * `xdg_config_home` - the shell's `$env.XDG_CONFIG_HOME`, if set
    ///
    /// # Returns
    ///
    /// The file's path, or `None` when the system has no config directory.
    pub fn file(xdg_config_home: Option<&str>) -> Option<PathBuf> {
        let home = match xdg_config_home.map(Path::new) {
            Some(xdg) if xdg.is_absolute() => xdg.to_path_buf(),
            _ => dirs::config_dir()?,
        };
        Some(home.join("nushell").join(FILE_NAME))
    }

    /// The settings saved at `path`; none when nothing has been saved yet.
    ///
    /// # Errors
    ///
    /// Returns `SavedError::Read` when the file is there but can't be read,
    /// and `SavedError::Parse` when it doesn't hold settings.
    pub fn load(path: &Path) -> Result<Self, SavedError> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(source) => {
                return Err(SavedError::Read {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        serde_json::from_str(&text).map_err(|source| SavedError::Parse {
            path: path.to_path_buf(),
            source,
        })
    }

    /// Save one more pick at `path`, keeping the others already there,
    /// including ones another window saved since this one opened.
    ///
    /// # Errors
    ///
    /// Returns the `SavedError` from reading the file, or `SavedError::Write`
    /// when it can't be written.
    pub fn remember(path: &Path, pick: Pick) -> Result<(), SavedError> {
        let mut saved = Self::load(path)?;
        saved.set(pick);
        saved.save(path)
    }

    fn set(&mut self, pick: Pick) {
        match pick {
            Pick::Theme(theme) => self.theme = Some(theme),
            Pick::FontSize(size) => self.font_size = Some(size),
            Pick::Font(font) => self.font = font,
            Pick::MonoFont(font) => self.mono_font = font,
            Pick::SettingsButton(shown) => self.settings_button = Some(shown),
        }
    }

    /// Write the settings to `path`, creating its directory. They go to a
    /// file beside it first, then take its place, so a window that reads
    /// them never finds half a file.
    fn save(&self, path: &Path) -> Result<(), SavedError> {
        let write = |source| SavedError::Write {
            path: path.to_path_buf(),
            source,
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(write)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|err| write(err.into()))?;
        let fresh = path.with_extension("json.new");
        std::fs::write(&fresh, text).map_err(write)?;
        std::fs::rename(&fresh, path).map_err(write)
    }

    /// The theme picked, if one was.
    pub fn theme(&self) -> Option<ThemeChoice> {
        self.theme
    }

    /// The font size picked, if one was.
    pub fn font_size(&self) -> Option<f32> {
        self.font_size
    }

    /// The text font picked, if one was.
    pub fn font(&self) -> Option<&str> {
        self.font.as_deref()
    }

    /// The monospace font picked, if one was.
    pub fn mono_font(&self) -> Option<&str> {
        self.mono_font.as_deref()
    }

    /// Whether the settings button shows, if that was picked.
    pub fn settings_button(&self) -> Option<bool> {
        self.settings_button
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of its own under the system temp directory, removed
    /// when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("gui-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_file_is_in_nushells_config_directory() {
        // `/xdg` has no drive letter, so Windows doesn't count it as absolute.
        let root = if cfg!(windows) { r"C:\xdg" } else { "/xdg" };
        let xdg = SavedSettings::file(Some(root)).expect("a path");
        assert_eq!(xdg, Path::new(root).join("nushell").join(FILE_NAME));
        let system = SavedSettings::file(Some("relative")).expect("a config dir");
        assert!(system.ends_with(Path::new("nushell").join(FILE_NAME)));
        assert_ne!(system, Path::new("relative/nushell").join(FILE_NAME));
    }

    #[test]
    fn picks_add_up_and_nothing_saved_reads_as_none() {
        let tmp = TempDir::new("saved-picks");
        let path = tmp.0.join("nushell").join(FILE_NAME);
        assert_eq!(
            SavedSettings::load(&path).expect("missing is fine"),
            SavedSettings::default()
        );

        SavedSettings::remember(&path, Pick::FontSize(18.0)).expect("saved");
        SavedSettings::remember(&path, Pick::Theme(ThemeChoice::Dark)).expect("saved");
        SavedSettings::remember(&path, Pick::Font(Some("Menlo".into()))).expect("saved");
        let saved = SavedSettings::load(&path).expect("read back");
        assert_eq!(saved.font_size(), Some(18.0));
        assert_eq!(saved.theme(), Some(ThemeChoice::Dark));
        assert_eq!(saved.font(), Some("Menlo"));
        assert_eq!(saved.mono_font(), None, "never picked");
        assert_eq!(saved.settings_button(), None);

        SavedSettings::remember(&path, Pick::Font(None)).expect("saved");
        assert_eq!(SavedSettings::load(&path).expect("read back").font(), None);
        let text = std::fs::read_to_string(&path).expect("the file");
        assert!(
            !text.contains("mono_font"),
            "only picks are written: {text}"
        );
    }

    #[test]
    fn a_broken_file_is_an_error_that_names_it() {
        let tmp = TempDir::new("saved-broken");
        std::fs::create_dir_all(&tmp.0).expect("dir");
        let path = tmp.0.join(FILE_NAME);
        std::fs::write(&path, "{font_size: big}").expect("write");
        let err = SavedSettings::load(&path).expect_err("not json");
        assert!(err.to_string().contains(FILE_NAME), "{err}");
    }
}
