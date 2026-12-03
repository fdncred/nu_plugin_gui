//! The kitty graphics protocol: one image, replaced in place by each frame,
//! or only its changed pixels where the terminal can edit an image's frame.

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
const TEMP_PREFIX: &str = "tty-graphics-protocol-nu_plugin_gui-";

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

/// The image id the frame edit probe draws, edits and deletes.
const PROBE_ID: u32 = 32;

/// A rectangle of a frame, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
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
    let pixels = Pixels {
        rgba: &frame.rgba,
        width: frame.width,
        height: frame.height,
    };
    transmit(&keys, "q=2", pixels, temp_files, out)
}

/// Append the codes that redraw only `rect` of image `id` from `frame`,
/// overwriting those pixels of the image's first frame (`a=f,r=1,X=1`).
/// The rest of the image stays as the last frame drew it.
///
/// # Errors
///
/// Fails as [`frame`] does.
pub fn frame_edit(
    frame: &Frame,
    rect: Rect,
    id: u32,
    temp_files: bool,
    out: &mut String,
) -> Result<(), String> {
    let rgba = crop(&frame.rgba, frame.width, rect);
    let keys = format!("a=f,i={id},r=1,x={},y={},X=1,q=2", rect.x, rect.y);
    let pixels = Pixels {
        rgba: &rgba,
        width: rect.width,
        height: rect.height,
    };
    // Every chunk of frame data names the action again.
    transmit(&keys, "a=f,q=2", pixels, temp_files, out)
}

/// The smallest rectangle holding every pixel that differs between two
/// frames `width` pixels wide, or `None` when they are the same.
pub fn changed(old: &[u8], new: &[u8], width: u32) -> Option<Rect> {
    let row = width as usize * 4;
    let rows = || old.chunks_exact(row).zip(new.chunks_exact(row));
    // Whole rows compare as one memcmp each.
    let top = rows().position(|(a, b)| a != b)?;
    let bottom = rows().rposition(|(a, b)| a != b)?;
    let (mut left, mut right) = (usize::MAX, 0);
    for (a, b) in rows().take(bottom + 1).skip(top) {
        let differs = || a.iter().zip(b).map(|(p, q)| p != q);
        if let (Some(first), Some(last)) = (differs().position(|d| d), differs().rposition(|d| d)) {
            left = left.min(first / 4);
            right = right.max(last / 4);
        }
    }
    Some(Rect {
        x: left as u32,
        y: top as u32,
        width: (right - left + 1) as u32,
        height: (bottom - top + 1) as u32,
    })
}

/// The codes that ask whether the terminal edits an image's frame: draw a
/// 1x1 image, edit it as [`frame_edit`] does, and delete it. A terminal
/// that can answers `OK` for [`PROBE_ID`] (see [`answered_ok`]).
pub fn frame_edit_probe() -> Option<String> {
    let png = png_bytes(&[0, 0, 0, 255], 1, 1).ok()?;
    let data = BASE64.encode(png);
    Some(format!(
        "\x1b_Ga=t,i={PROBE_ID},f=100,q=2;{data}\x1b\\\
         \x1b_Ga=f,i={PROBE_ID},r=1,x=0,y=0,X=1,f=100;{data}\x1b\\{}",
        delete(PROBE_ID)
    ))
}

/// Whether the terminal's answers say the frame edit probe worked.
pub fn edits_frames(replies: &str) -> bool {
    answered_ok(replies, PROBE_ID)
}

/// Whether `replies` hold an `OK` for image `id`. Terminals may repeat
/// other keys before it, as Rex's `ESC _ G i=32,r=1;OK` does.
pub fn answered_ok(replies: &str, id: u32) -> bool {
    let start = format!("\x1b_Gi={id}");
    replies.match_indices(&start).any(|(at, _)| {
        let rest = &replies[at + start.len()..];
        let reply = rest.find("\x1b\\").map_or(rest, |end| &rest[..end]);
        reply.starts_with([',', ';']) && reply.ends_with(";OK")
    })
}

/// Pixels to send: whole rows of RGBA.
#[derive(Clone, Copy)]
struct Pixels<'a> {
    rgba: &'a [u8],
    width: u32,
    height: u32,
}

/// Append the codes that send `pixels` with the control `keys`, chunked
/// inline as PNG, or with `temp_files` raw through a temporary file.
/// Chunks after the first carry `continuation`'s keys.
fn transmit(
    keys: &str,
    continuation: &str,
    pixels: Pixels<'_>,
    temp_files: bool,
    out: &mut String,
) -> Result<(), String> {
    if temp_files {
        let path = temp_path();
        std::fs::write(&path, pixels.rgba)
            .map_err(|err| format!("writing {}: {err}", path.display()))?;
        let _ = write!(
            out,
            "\x1b_G{keys},f=32,s={},v={},t=t;",
            pixels.width, pixels.height
        );
        BASE64.encode_string(path.as_os_str().as_encoded_bytes(), out);
        out.push_str("\x1b\\");
        return Ok(());
    }
    let png = png_bytes(pixels.rgba, pixels.width, pixels.height)?;
    let chunks = png.chunks(CHUNK);
    let last = chunks.len().saturating_sub(1);
    for (index, chunk) in chunks.enumerate() {
        let more = u8::from(index != last);
        if index == 0 {
            let _ = write!(out, "\x1b_G{keys},f=100,m={more};");
        } else {
            let _ = write!(out, "\x1b_G{continuation},m={more};");
        }
        BASE64.encode_string(chunk, out);
        out.push_str("\x1b\\");
    }
    Ok(())
}

/// The RGBA of `rect` in a frame `width` pixels wide.
fn crop(rgba: &[u8], width: u32, rect: Rect) -> Vec<u8> {
    let row = width as usize * 4;
    let (start, len) = (rect.x as usize * 4, rect.width as usize * 4);
    let mut out = Vec::with_capacity(len * rect.height as usize);
    for line in rgba
        .chunks_exact(row)
        .skip(rect.y as usize)
        .take(rect.height as usize)
    {
        out.extend_from_slice(&line[start..start + len]);
    }
    out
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
    fn only_the_changed_pixels_are_found() {
        // 4x3, black; then two pixels change, at (1, 0) and (2, 1).
        let old = vec![0; 4 * 3 * 4];
        let mut new = old.clone();
        new[4] = 9;
        new[(4 + 2) * 4 + 3] = 9;
        assert_eq!(changed(&old, &old, 4), None);
        let rect = changed(&old, &new, 4).expect("changed");
        assert_eq!(
            rect,
            Rect {
                x: 1,
                y: 0,
                width: 2,
                height: 2
            }
        );
        let cropped = crop(&new, 4, rect);
        assert_eq!(cropped.len(), 2 * 2 * 4);
        assert_eq!((cropped[0], cropped[4 * 2 + 4 + 3]), (9, 9));
    }

    #[test]
    fn an_edit_names_the_action_in_every_chunk() {
        // Noise, so the PNG spans several chunks.
        let mut seed = 1u32;
        let rgba: Vec<u8> = (0..64 * 64 * 4)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) as u8
            })
            .collect();
        let frame = Frame {
            rgba,
            width: 64,
            height: 64,
            view: tiny().view,
        };
        let rect = Rect {
            x: 0,
            y: 8,
            width: 64,
            height: 56,
        };
        let mut out = String::new();
        frame_edit(&frame, rect, 7, false, &mut out).expect("encodes");
        assert!(out.starts_with("\x1b_Ga=f,i=7,r=1,x=0,y=8,X=1,q=2,f=100,m=1;"));
        let chunks = out.matches("\x1b_G").count();
        assert!(chunks > 1);
        assert_eq!(out.matches("\x1b_Ga=f,q=2,m=").count(), chunks - 1);
    }

    #[test]
    fn reads_ok_answers_with_or_without_other_keys() {
        assert!(edits_frames("\x1b_Gi=32,r=1;OK\x1b\\\x1b[?62;22c"));
        assert!(edits_frames("\x1b_Gi=32;OK\x1b\\"));
        assert!(!edits_frames("\x1b_Gi=32;EINVAL:unknown action\x1b\\"));
        assert!(!edits_frames("\x1b_Gi=321;OK\x1b\\"));
        assert!(frame_edit_probe().is_some_and(|probe| probe.ends_with(&delete(32))));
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
