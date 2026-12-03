//! The terminal on Unix: `/dev/tty` in raw mode.
//!
//! The plugin runs in its own process group, so it first asks nushell for
//! the terminal's foreground; reading the terminal from the background
//! would stop the plugin with SIGTTIN.

use std::fs::{File, OpenOptions};
use std::io::{IsTerminal as _, Read as _, Write as _};
use std::os::fd::AsRawFd as _;
use std::path::PathBuf;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use nu_plugin::EngineInterface;

use super::{Caps, WindowSize, kitty};

pub struct Tty {
    file: File,
    saved: libc::termios,
    // Dropped after `drop` has restored the mode: setting the mode from
    // outside the terminal's foreground would stop the plugin (SIGTTOU).
    _foreground: Box<dyn std::any::Any>,
}

impl Tty {
    /// Open the terminal, take its foreground and put it in raw mode.
    pub fn open(engine: &EngineInterface) -> Result<Tty, String> {
        // In local-socket mode the plugin's stdin is nushell's. When that
        // isn't a terminal, nushell can't hand the terminal over either.
        if !engine.is_using_stdio() && !std::io::stdin().is_terminal() {
            return Err("stdin is not a terminal".into());
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/tty")
            .map_err(|err| format!("no terminal: {err}"))?;
        let foreground = engine
            .enter_foreground()
            .map_err(|err| format!("couldn't take the terminal's foreground: {err}"))?;
        let fd = file.as_raw_fd();
        // SAFETY: plain libc calls on a descriptor this function holds open.
        let (owner, us) = unsafe { (libc::tcgetpgrp(fd), libc::getpgrp()) };
        if owner != us {
            return Err("the plugin isn't in the terminal's foreground".into());
        }
        // SAFETY: `termios` is plain data that tcgetattr fills in, and the
        // descriptor is open.
        let saved = unsafe {
            let mut saved: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(fd, &mut saved) != 0 {
                return Err("couldn't read the terminal's mode".into());
            }
            let mut raw = saved;
            libc::cfmakeraw(&mut raw);
            if libc::tcsetattr(fd, libc::TCSANOW, &raw) != 0 {
                return Err("couldn't put the terminal in raw mode".into());
            }
            saved
        };
        Ok(Tty {
            file,
            saved,
            _foreground: Box::new(foreground),
        })
    }

    /// Add a query for a three-byte kitty image in a temporary file: a
    /// terminal on this machine reads it and deletes it. Returns the file,
    /// to delete if nobody took it.
    pub fn temp_file_query(&self, query: &mut Vec<u8>) -> Option<PathBuf> {
        let path = kitty::temp_path();
        std::fs::write(&path, [0u8; 3]).ok()?;
        query.extend_from_slice(b"\x1b_Gi=33,s=1,v=1,a=q,t=t,f=24;");
        query.extend_from_slice(
            BASE64
                .encode(path.as_os_str().as_encoded_bytes())
                .as_bytes(),
        );
        query.extend_from_slice(b"\x1b\\");
        Some(path)
    }

    /// Whether to send the kitty graphics queries. tmux doesn't pass kitty
    /// graphics on, and it takes a kitty command for the window's title,
    /// which stays after the GUI closes, so none go out inside it.
    pub fn asks_kitty(&self) -> bool {
        !in_tmux()
    }

    /// tmux answers device attributes for itself, so it may report sixel
    /// when the terminal it draws on has none.
    pub fn adjust_caps(&self, caps: &mut Caps) {
        if in_tmux() {
            caps.sixel = caps.sixel && tmux_terminal_has_sixel();
        }
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.file
            .write_all(bytes)
            .and_then(|()| self.file.flush())
            .map_err(|err| format!("writing to the terminal: {err}"))
    }

    /// Columns, rows and, when the terminal fills them in, cell pixels.
    pub fn size(&self) -> Result<WindowSize, String> {
        window_size(&self.file)
    }

    pub fn writer(&self) -> Result<File, String> {
        self.file
            .try_clone()
            .map_err(|err| format!("sharing the terminal: {err}"))
    }

    pub fn reader(&self) -> Result<Reader, String> {
        Ok(Reader {
            file: self.writer()?,
        })
    }
}

impl Drop for Tty {
    fn drop(&mut self) {
        // Restore the mode once output has drained, and throw away input
        // nobody read, such as mouse reports sent while the GUI closed,
        // so the shell doesn't get them as typing.
        // SAFETY: restores the mode read in `open` on the same descriptor.
        unsafe {
            libc::tcsetattr(self.file.as_raw_fd(), libc::TCSAFLUSH, &self.saved);
        }
    }
}

pub struct Reader {
    file: File,
}

impl Reader {
    /// Wait up to `wait` for input and append it to `buf`. Returns false
    /// when nothing came. Uses `select`, since macOS can't `poll` a
    /// terminal.
    pub fn read(&mut self, wait: Duration, buf: &mut Vec<u8>) -> Result<bool, String> {
        let fd = self.file.as_raw_fd();
        // `as _` takes the fields' own types: libc deprecates naming them
        // on musl, where they are changing size.
        let mut timeout = libc::timeval {
            tv_sec: wait.as_secs() as _,
            tv_usec: wait.subsec_micros() as _,
        };
        // SAFETY: `fd_set` is plain data set up by FD_ZERO and FD_SET for
        // one open descriptor below FD_SETSIZE.
        let ready = unsafe {
            let mut readable: libc::fd_set = std::mem::zeroed();
            libc::FD_ZERO(&mut readable);
            libc::FD_SET(fd, &mut readable);
            libc::select(
                fd + 1,
                &mut readable,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut timeout,
            )
        };
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                return Ok(false);
            }
            return Err(format!("waiting for the terminal: {err}"));
        }
        if ready == 0 {
            return Ok(false);
        }
        let mut chunk = [0u8; 4096];
        let read = self
            .file
            .read(&mut chunk)
            .map_err(|err| format!("reading from the terminal: {err}"))?;
        if read == 0 {
            return Err("the terminal closed".into());
        }
        buf.extend_from_slice(&chunk[..read]);
        Ok(true)
    }

    pub fn size(&self) -> Result<WindowSize, String> {
        window_size(&self.file)
    }
}

/// The window's size in cells and, when the terminal says, a cell's pixels.
fn window_size(file: &File) -> Result<WindowSize, String> {
    // SAFETY: `winsize` is plain data that TIOCGWINSZ fills in, on an open
    // descriptor.
    let size = unsafe {
        let mut size: libc::winsize = std::mem::zeroed();
        (libc::ioctl(file.as_raw_fd(), libc::TIOCGWINSZ, &mut size) == 0).then_some(size)
    }
    .ok_or_else(|| "couldn't read the window size".to_string())?;
    let (columns, rows) = (u32::from(size.ws_col), u32::from(size.ws_row));
    let cell = (size.ws_xpixel > 0 && columns > 0 && rows > 0).then(|| {
        (
            u32::from(size.ws_xpixel) / columns,
            u32::from(size.ws_ypixel) / rows,
        )
    });
    Ok(WindowSize {
        columns,
        rows,
        cell,
    })
}

/// Whether the terminal tmux draws on takes sixel images, from tmux's own
/// record of that terminal's features.
fn in_tmux() -> bool {
    std::env::var_os("TMUX").is_some()
}

fn tmux_terminal_has_sixel() -> bool {
    std::process::Command::new("tmux")
        .args(["display-message", "-p", "#{client_termfeatures}"])
        .output()
        .is_ok_and(|output| {
            output.status.success()
                && String::from_utf8_lossy(&output.stdout)
                    .split(',')
                    .any(|feature| feature.trim() == "sixel")
        })
}
