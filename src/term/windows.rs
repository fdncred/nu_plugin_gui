//! The terminal on Windows: the console, with virtual-terminal input and
//! output. Windows Terminal answers the same queries and sends the same key
//! and mouse sequences as a Unix terminal; they arrive as key events, one
//! character each.

use std::fs::{File, OpenOptions};
use std::io::{IsTerminal as _, Write as _};
use std::os::windows::io::AsRawHandle as _;
use std::path::PathBuf;
use std::time::Duration;

use nu_plugin::EngineInterface;
use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Console::{
    CONSOLE_MODE, CONSOLE_SCREEN_BUFFER_INFO, ENABLE_PROCESSED_OUTPUT,
    ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, FlushConsoleInputBuffer,
    GetConsoleMode, GetConsoleScreenBufferInfo, INPUT_RECORD, KEY_EVENT, ReadConsoleInputW,
    SetConsoleMode,
};
use windows_sys::Win32::System::Threading::WaitForSingleObject;

use super::{Caps, WindowSize};

pub struct Tty {
    input: File,
    output: File,
    saved_input: CONSOLE_MODE,
    saved_output: CONSOLE_MODE,
}

impl Tty {
    /// Open the console and switch it to virtual-terminal input and output.
    pub fn open(_engine: &EngineInterface) -> Result<Tty, String> {
        if !std::io::stdin().is_terminal() {
            return Err("stdin is not a console".into());
        }
        let open = |name: &str| {
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(name)
                .map_err(|err| format!("no console: {err}"))
        };
        let input = open("CONIN$")?;
        let output = open("CONOUT$")?;
        let saved_input = mode(&input)?;
        let saved_output = mode(&output)?;
        set_mode(&input, ENABLE_VIRTUAL_TERMINAL_INPUT)?;
        if let Err(err) = set_mode(
            &output,
            saved_output | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING,
        ) {
            let _ = set_mode(&input, saved_input);
            return Err(err);
        }
        Ok(Tty {
            input,
            output,
            saved_input,
            saved_output,
        })
    }

    /// Windows terminals don't read images from files.
    pub fn temp_file_query(&self, _query: &mut Vec<u8>) -> Option<PathBuf> {
        None
    }

    /// Every Windows terminal gets the kitty graphics queries.
    pub fn asks_kitty(&self) -> bool {
        true
    }

    pub fn adjust_caps(&self, caps: &mut Caps) {
        caps.temp_files = false;
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.output
            .write_all(bytes)
            .and_then(|()| self.output.flush())
            .map_err(|err| format!("writing to the console: {err}"))
    }

    /// Columns and rows of the visible window. The console doesn't know
    /// its cells' pixels; the probe asks the terminal.
    pub fn size(&self) -> Result<WindowSize, String> {
        window_size(&self.output)
    }

    pub fn writer(&self) -> Result<File, String> {
        self.output
            .try_clone()
            .map_err(|err| format!("sharing the console: {err}"))
    }

    pub fn reader(&self) -> Result<Reader, String> {
        let clone = |file: &File| {
            file.try_clone()
                .map_err(|err| format!("sharing the console: {err}"))
        };
        Ok(Reader {
            input: clone(&self.input)?,
            output: clone(&self.output)?,
        })
    }
}

impl Drop for Tty {
    fn drop(&mut self) {
        // Throw away input nobody read, such as mouse reports sent while
        // the GUI closed, so the shell doesn't get them as typing.
        // SAFETY: flushes an open console input handle.
        unsafe {
            FlushConsoleInputBuffer(self.input.as_raw_handle() as HANDLE);
        }
        let _ = set_mode(&self.input, self.saved_input);
        let _ = set_mode(&self.output, self.saved_output);
    }
}

pub struct Reader {
    input: File,
    output: File,
}

impl Reader {
    /// Wait up to `wait` for input and append its characters to `buf`.
    /// Returns false when nothing came.
    pub fn read(&mut self, wait: Duration, buf: &mut Vec<u8>) -> Result<bool, String> {
        let handle = self.input.as_raw_handle() as HANDLE;
        let millis = u32::try_from(wait.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: waits on an open console input handle.
        if unsafe { WaitForSingleObject(handle, millis) } != WAIT_OBJECT_0 {
            return Ok(false);
        }
        let mut records = [INPUT_RECORD::default(); 64];
        let mut read = 0u32;
        // SAFETY: `records` has room for as many records as it asks for.
        let ok = unsafe {
            ReadConsoleInputW(
                handle,
                records.as_mut_ptr(),
                records.len() as u32,
                &mut read,
            )
        };
        if ok == 0 {
            return Err("couldn't read the console's input".into());
        }
        let mut units = Vec::new();
        for record in records.iter().take(read as usize) {
            if u32::from(record.EventType) != KEY_EVENT {
                continue;
            }
            // SAFETY: a KEY_EVENT record holds a key event.
            let key = unsafe { record.Event.KeyEvent };
            // SAFETY: with ReadConsoleInputW, the character is UTF-16.
            let unit = unsafe { key.uChar.UnicodeChar };
            if key.bKeyDown != 0 && unit != 0 {
                for _ in 0..key.wRepeatCount.max(1) {
                    units.push(unit);
                }
            }
        }
        buf.extend_from_slice(String::from_utf16_lossy(&units).as_bytes());
        Ok(true)
    }

    pub fn size(&self) -> Result<WindowSize, String> {
        window_size(&self.output)
    }
}

fn mode(file: &File) -> Result<CONSOLE_MODE, String> {
    let mut mode: CONSOLE_MODE = 0;
    // SAFETY: reads the mode of an open console handle.
    if unsafe { GetConsoleMode(file.as_raw_handle() as HANDLE, &mut mode) } == 0 {
        return Err("couldn't read the console's mode".into());
    }
    Ok(mode)
}

fn set_mode(file: &File, mode: CONSOLE_MODE) -> Result<(), String> {
    // SAFETY: sets the mode of an open console handle.
    if unsafe { SetConsoleMode(file.as_raw_handle() as HANDLE, mode) } == 0 {
        return Err("couldn't change the console's mode".into());
    }
    Ok(())
}

/// The visible window, in cells.
fn window_size(output: &File) -> Result<WindowSize, String> {
    // SAFETY: `info` is plain data the call fills in.
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is an open console output.
    let ok = unsafe { GetConsoleScreenBufferInfo(output.as_raw_handle() as HANDLE, &mut info) };
    if ok == 0 {
        return Err("couldn't read the console's size".into());
    }
    let window = info.srWindow;
    let span = |from: i16, to: i16| u32::try_from(i32::from(to) - i32::from(from) + 1).unwrap_or(0);
    Ok(WindowSize {
        columns: span(window.Left, window.Right),
        rows: span(window.Top, window.Bottom),
        cell: None,
    })
}
