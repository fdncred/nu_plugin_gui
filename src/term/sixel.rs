//! Sixel output, for terminals without kitty graphics.
//!
//! A sixel image is drawn pixel for pixel, so a frame is first resampled to
//! the exact size of the cells it covers.

use icy_sixel::{EncodeOptions, QuantizeMethod};

use super::Frame;

/// Append `frame` as one sixel image at the cursor.
///
/// # Errors
///
/// Fails when the encoder rejects the image.
pub fn frame(frame: &Frame, background: Option<[u8; 3]>, out: &mut String) -> Result<(), String> {
    let (width, height) = frame.view.pixels();
    let mut rgba = if (frame.width, frame.height) == (width, height) {
        frame.rgba.clone()
    } else {
        resample(&frame.rgba, frame.width, frame.height, width, height)
    };
    // GUI frames are opaque, but a known background keeps any soft edges
    // smooth; without one, sixel leaves mostly clear pixels out.
    if let Some(background) = background {
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            for (channel, under) in pixel.iter_mut().zip(background) {
                let over = u32::from(*channel) * alpha + u32::from(under) * (255 - alpha);
                *channel = ((over + 127) / 255) as u8;
            }
            pixel[3] = 255;
        }
    }
    let options = EncodeOptions {
        max_colors: 256,
        // No dithering: a GUI is flat colors and text, which dithering
        // only speckles.
        diffusion: 0.0,
        quantize_method: QuantizeMethod::Wu,
    };
    let sixel = icy_sixel::sixel_encode(&rgba, width as usize, height as usize, &options)
        .map_err(|err| format!("couldn't encode the sixel image: {err}"))?;
    out.push_str(&sixel);
    Ok(())
}

/// Scale RGBA pixels to `width` × `height`, averaging the source pixels
/// under each target pixel.
fn resample(rgba: &[u8], from_w: u32, from_h: u32, width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0u8; (width * height * 4) as usize];
    if from_w == 0 || from_h == 0 {
        return out;
    }
    let span = |target: u32, size: u32, from: u32| {
        let start = (u64::from(target) * u64::from(from) / u64::from(size)) as u32;
        let end = ((u64::from(target + 1) * u64::from(from)).div_ceil(u64::from(size)) as u32)
            .clamp(start + 1, from);
        (start, end)
    };
    for y in 0..height {
        let (y0, y1) = span(y, height, from_h);
        for x in 0..width {
            let (x0, x1) = span(x, width, from_w);
            let mut sum = [0u32; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let at = ((sy * from_w + sx) * 4) as usize;
                    for (total, channel) in sum.iter_mut().zip(&rgba[at..at + 4]) {
                        *total += u32::from(*channel);
                    }
                }
            }
            let count = (y1 - y0) * (x1 - x0);
            let at = ((y * width + x) * 4) as usize;
            for (pixel, total) in out[at..at + 4].iter_mut().zip(sum) {
                *pixel = (total / count) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::View;
    use super::*;

    #[test]
    fn halves_by_averaging() {
        // 2 × 2: black, white / white, black → one mid-gray pixel.
        let rgba = [
            0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 255,
        ];
        assert_eq!(resample(&rgba, 2, 2, 1, 1), vec![127, 127, 127, 255]);
    }

    #[test]
    fn encodes_at_the_views_size() {
        let view = View {
            columns: 2,
            rows: 1,
            cell: (3, 6),
            pixel_mouse: false,
        };
        let frame = Frame {
            rgba: vec![200; 12 * 12 * 4],
            width: 12,
            height: 12,
            view,
        };
        let mut out = String::new();
        super::frame(&frame, None, &mut out).expect("encodes");
        let decoded = icy_sixel::SixelImage::decode(out.as_bytes()).expect("decodes");
        assert_eq!((decoded.width, decoded.height), (6, 6));
    }
}
