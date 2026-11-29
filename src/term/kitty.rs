//! The kitty graphics protocol: one image, replaced in place by each frame.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

use super::Frame;

/// Input bytes per escape code: 3072 bytes are 4096 base64 characters, the
/// protocol's limit for one chunk.
const CHUNK: usize = 3072;

/// The start of every temporary file name this plugin writes. Terminals
/// only delete files in the temporary directory whose names contain
/// `tty-graphics-protocol`.
const TEMP_PREFIX: &str = "tty-graphics-protocol-nu_plugin_gpui-";

/// How old a temporary file must be before [`sweep_temp_files`] takes it.
/// A terminal reads its files within milliseconds, so an older one belongs
/// to a frame that never got there.
const STALE: Duration = Duration::from_secs(60);

/// A new temporary file name the terminal will read and delete.
pub fn temp_path() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let next = NEXT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("{TEMP_PREFIX}{}-{next}", std::process::id()))
}

/// Delete this plugin's temporary image files that no terminal took.
pub fn sweep_temp_files() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let ours = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(TEMP_PREFIX));
        let stale = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > STALE);
        if ours && stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Append the codes that show `frame` over its view's cells at the cursor,
/// replacing the image `id` showed before. The cursor stays put (`C=1`) and
/// the terminal sends no reply (`q=2`).
///
/// With `temp_files`, the pixels go raw into a file the terminal reads and
/// deletes; otherwise they go inline as PNG.
///
/// # Errors
///
/// Fails when the file can't be written or the PNG can't be encoded.
pub fn frame(frame: &Frame, id: u32, temp_files: bool, out: &mut String) -> Result<(), String> {
    let keys = format!(
        "a=T,i={id},p=1,q=2,C=1,c={},r={}",
        frame.view.columns, frame.view.rows
    );
    if temp_files {
        let path = temp_path();
        std::fs::write(&path, &frame.rgba)
            .map_err(|err| format!("writing {}: {err}", path.display()))?;
        let _ = write!(
            out,
            "\x1b_G{keys},f=32,s={},v={},t=t;",
            frame.width, frame.height
        );
        BASE64.encode_string(path.as_os_str().as_encoded_bytes(), out);
        out.push_str("\x1b\\");
        return Ok(());
    }
    let png = png_bytes(&frame.rgba, frame.width, frame.height)?;
    let chunks = png.chunks(CHUNK);
    let last = chunks.len().saturating_sub(1);
    for (index, chunk) in chunks.enumerate() {
        let more = u8::from(index != last);
        if index == 0 {
            let _ = write!(out, "\x1b_G{keys},f=100,m={more};");
        } else {
            let _ = write!(out, "\x1b_Gq=2,m={more};");
        }
        BASE64.encode_string(chunk, out);
        out.push_str("\x1b\\");
    }
    Ok(())
}

/// The code that deletes image `id` and its placement.
pub fn delete(id: u32) -> String {
    format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\")
}

fn png_bytes(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let err = |err: png::EncodingError| format!("encoding a frame: {err}");
    let mut writer = encoder.write_header().map_err(err)?;
    writer.write_image_data(rgba).map_err(err)?;
    writer.finish().map_err(err)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::super::View;
    use super::*;

    fn tiny() -> Frame {
        Frame {
            rgba: vec![255; 2 * 2 * 4],
            width: 2,
            height: 2,
            view: View {
                columns: 10,
                rows: 5,
                cell: (8, 16),
                pixel_mouse: false,
            },
        }
    }

    #[test]
    fn inline_png_replaces_the_same_image() {
        let mut out = String::new();
        frame(&tiny(), 7, false, &mut out).expect("encodes");
        assert!(out.starts_with("\x1b_Ga=T,i=7,p=1,q=2,C=1,c=10,r=5,f=100,m=0;"));
        assert!(out.ends_with("\x1b\\"));
    }

    #[test]
    fn temp_file_names_the_file() {
        let mut out = String::new();
        frame(&tiny(), 7, true, &mut out).expect("writes");
        assert!(out.starts_with("\x1b_Ga=T,i=7,p=1,q=2,C=1,c=10,r=5,f=32,s=2,v=2,t=t;"));
        let start = out.find(";").expect("payload") + 1;
        let end = out.len() - 2;
        let name = BASE64.decode(&out[start..end]).expect("base64");
        let path = PathBuf::from(String::from_utf8(name).expect("utf8"));
        assert_eq!(std::fs::read(&path).expect("file").len(), 16);
        let _ = std::fs::remove_file(path);
    }
}
