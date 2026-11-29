//! Colors, sizes and other small look-and-feel decisions.

use std::ops::Range;

use gpui::component::Theme;
use gpui::{
    FontStyle, FontWeight, HighlightStyle, Hsla, Rgba, StrikethroughStyle, StyledText,
    UnderlineStyle, px, rgb,
};

use crate::model::Session;
use crate::model::ansi;
use crate::model::paint::{Color as TermColor, Spans, Style as TermStyle};
use crate::model::widget::Kind;

/// Window size when `gui run --size` isn't given: roomy for data, compact
/// for a form of controls.
pub fn default_size(session: &Session) -> (f32, f32) {
    let widgets = session.app.iter();
    if widgets
        .iter()
        .any(|w| w.kind.fills() && !w.kind.is_container())
    {
        return (1000.0, 680.0);
    }
    let controls = widgets.iter().filter(|w| !w.kind.is_container()).count() as f32;
    (560.0, (96.0 + 48.0 * controls).clamp(180.0, 720.0))
}

/// A color by name (red, green, ...) from the theme, or `#rrggbb`.
pub fn color(name: &str, theme: &Theme) -> Option<Hsla> {
    let lower = name.trim().to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix('#') {
        let hex = match hex.len() {
            3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
            6 => hex.to_string(),
            _ => return None,
        };
        return u32::from_str_radix(&hex, 16).ok().map(|n| rgb(n).into());
    }
    Some(match lower.as_str() {
        "red" => theme.red,
        "green" => theme.green,
        "blue" => theme.blue,
        "yellow" => theme.yellow,
        "magenta" | "purple" => theme.magenta,
        "cyan" => theme.cyan,
        "primary" => theme.primary,
        "danger" | "error" => theme.danger,
        "success" => theme.success,
        "warning" => theme.warning,
        "info" => theme.info,
        "muted" | "gray" | "grey" => theme.muted_foreground,
        "foreground" | "default" => theme.foreground,
        "white" => gpui::white(),
        "black" => gpui::black(),
        _ => return None,
    })
}

/// Whether a widget keeps its natural width inside a column instead of
/// stretching across it.
pub fn natural_width(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Button { .. }
            | Kind::Checkbox { .. }
            | Kind::Switch { .. }
            | Kind::Radio(_)
            | Kind::Label(_)
    )
}

/// Pixel width of a table column for its header and first cells.
pub fn column_width(header: &str, cells: &[&str], font_size: f32) -> f32 {
    let chars = cells
        .iter()
        .take(200)
        .map(|c| c.chars().count())
        .chain(std::iter::once(header.chars().count() + 2))
        .max()
        .unwrap_or(4);
    (chars as f32 * font_size * 0.6 + 24.0).clamp(56.0, 420.0)
}

/// How much a dim (SGR 2) run fades, as fffinder draws it.
const DIM_FADE: f32 = 0.35;

/// The least contrast a colored run keeps against what it's drawn on, as
/// WCAG measures it (3:1 is its floor for large text). `LS_COLORS` and
/// `color_config` are usually picked for a dark terminal, and their pale
/// yellows and greens would vanish on a light window; terminals have a
/// "minimum contrast" setting for the same reason.
const MIN_CONTRAST: f32 = 3.0;

/// A terminal style as GPUI draws it. The six colors from red to cyan and
/// their bright versions come from the window's theme, so text from
/// `nu-highlight` or `LS_COLORS` reads on a light window as well as a dark
/// one. Black, white, the 256-color palette and 24-bit colors keep the
/// values a terminal gives them.
pub fn highlight(style: &TermStyle, theme: &Theme) -> HighlightStyle {
    let font = style.font_style;
    let mut color = style.foreground.map(|c| term_color(c, theme));
    let mut background = style.background.map(|c| term_color(c, theme));
    if font.reverse {
        (color, background) = (
            Some(background.unwrap_or(theme.background)),
            Some(color.unwrap_or(theme.foreground)),
        );
    }
    if font.hidden {
        color = Some(gpui::transparent_black());
    } else {
        let behind = background.unwrap_or(theme.background);
        color = color.map(|c| readable(c, behind));
    }
    HighlightStyle {
        color,
        background_color: background,
        font_weight: font.bold.then_some(FontWeight::BOLD),
        font_style: font.italic.then_some(FontStyle::Italic),
        underline: font.underline.then(|| UnderlineStyle {
            thickness: px(1.),
            color: style.underline.map(|c| term_color(c, theme)),
            wavy: false,
        }),
        strikethrough: font.strikethrough.then(|| StrikethroughStyle {
            thickness: px(1.),
            color: None,
        }),
        fade_out: font.dimmed.then_some(DIM_FADE),
    }
}

/// [`highlight`] for every run of `spans`.
pub fn highlights(spans: &Spans, theme: &Theme) -> Vec<(Range<usize>, HighlightStyle)> {
    spans
        .iter()
        .map(|(range, style)| (range.clone(), highlight(style, theme)))
        .collect()
}

/// `text` drawn in the colors its ANSI escapes ask for, without the escapes.
pub fn ansi_text(text: String, theme: &Theme) -> StyledText {
    match ansi::parse(&text) {
        Some(painted) => {
            let runs = highlights(&painted.spans, theme);
            StyledText::new(painted.text).with_highlights(runs)
        }
        None => StyledText::new(text),
    }
}

/// `text` drawn plain up to byte `from` and in `style` after it: a file
/// name in its `LS_COLORS` (`from` is 0), or the value in a tree's
/// `key: value`.
pub fn styled_from(
    text: String,
    from: usize,
    style: Option<TermStyle>,
    theme: &Theme,
) -> StyledText {
    let rest = from.min(text.len())..text.len();
    let styled = StyledText::new(text);
    match style {
        Some(style) => styled.with_highlights([(rest, highlight(&style, theme))]),
        None => styled,
    }
}

fn term_color(color: TermColor, theme: &Theme) -> Hsla {
    match palette_index(color) {
        Ok(1) => theme.red,
        Ok(2) => theme.green,
        Ok(3) => theme.yellow,
        Ok(4) => theme.blue,
        Ok(5) => theme.magenta,
        Ok(6) => theme.cyan,
        Ok(9) => theme.red_light,
        Ok(10) => theme.green_light,
        Ok(11) => theme.yellow_light,
        Ok(12) => theme.blue_light,
        Ok(13) => theme.magenta_light,
        Ok(14) => theme.cyan_light,
        Ok(n) => rgb_color(xterm_rgb(n)),
        Err(rgb) => rgb_color(rgb),
    }
}

/// A color's index in the 256-color palette, or its 24-bit value.
fn palette_index(color: TermColor) -> Result<u8, (u8, u8, u8)> {
    Ok(match color {
        TermColor::Black => 0,
        TermColor::Red => 1,
        TermColor::Green => 2,
        TermColor::Yellow => 3,
        TermColor::Blue => 4,
        TermColor::Magenta => 5,
        TermColor::Cyan => 6,
        TermColor::White => 7,
        TermColor::BrightBlack => 8,
        TermColor::BrightRed => 9,
        TermColor::BrightGreen => 10,
        TermColor::BrightYellow => 11,
        TermColor::BrightBlue => 12,
        TermColor::BrightMagenta => 13,
        TermColor::BrightCyan => 14,
        TermColor::BrightWhite => 15,
        TermColor::Fixed(n) => n,
        TermColor::RGB(r, g, b) => return Err((r, g, b)),
    })
}

/// xterm's value for a 256-color palette index: 16 base colors, a 6x6x6
/// cube, then 24 grays.
fn xterm_rgb(n: u8) -> (u8, u8, u8) {
    const BASE: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (205, 0, 0),
        (0, 205, 0),
        (205, 205, 0),
        (0, 0, 238),
        (205, 0, 205),
        (0, 205, 205),
        (229, 229, 229),
        (127, 127, 127),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (92, 92, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    match n {
        0..=15 => BASE[usize::from(n)],
        16..=231 => {
            let i = n - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            (level(i / 36), level((i / 6) % 6), level(i % 6))
        }
        _ => {
            let v = 8 + (n - 232) * 10;
            (v, v, v)
        }
    }
}

/// `color` made lighter or darker, keeping its hue, until it has
/// [`MIN_CONTRAST`] against `background`. Colors that already have it are
/// left alone.
fn readable(color: Hsla, background: Hsla) -> Hsla {
    let behind = luminance(background);
    if contrast(luminance(color), behind) >= MIN_CONTRAST {
        return color;
    }
    // Away from the background: darker on a light one, lighter on a dark
    // one. Lightness moves luminance one way only, so a binary search finds
    // the smallest change that is enough.
    let toward = if behind > 0.18 { 0.0 } else { 1.0 };
    let (mut near, mut far) = (color.l, toward);
    for _ in 0..12 {
        let mid = (near + far) / 2.0;
        if contrast(luminance(Hsla { l: mid, ..color }), behind) >= MIN_CONTRAST {
            far = mid;
        } else {
            near = mid;
        }
    }
    Hsla { l: far, ..color }
}

/// WCAG's relative luminance: 0 for black, 1 for white.
fn luminance(color: Hsla) -> f32 {
    let Rgba { r, g, b, .. } = color.into();
    let linear = |c: f32| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// WCAG's contrast ratio between two luminances, from 1 to 21.
fn contrast(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn rgb_color((r, g, b): (u8, u8, u8)) -> Hsla {
    Rgba {
        r: f32::from(r) / 255.,
        g: f32::from(g) / 255.,
        b: f32::from(b) / 255.,
        a: 1.,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xterm_palette_has_cube_and_grays() {
        assert_eq!(xterm_rgb(1), (205, 0, 0));
        assert_eq!(xterm_rgb(16), (0, 0, 0));
        assert_eq!(xterm_rgb(81), (95, 215, 255));
        assert_eq!(xterm_rgb(186), (215, 215, 135));
        assert_eq!(xterm_rgb(231), (255, 255, 255));
        assert_eq!(xterm_rgb(243), (118, 118, 118));
    }

    #[test]
    fn faint_colors_are_pushed_away_from_the_background() {
        let white = rgb_color((255, 255, 255));
        let black = rgb_color((0, 0, 0));
        // 38;5;186, a pale yellow that reads on black and not on white.
        let pale = rgb_color(xterm_rgb(186));
        assert!(contrast(luminance(pale), luminance(white)) < MIN_CONTRAST);

        let on_white = readable(pale, white);
        assert!(contrast(luminance(on_white), luminance(white)) >= MIN_CONTRAST);
        assert!(on_white.l < pale.l, "darker on white");
        assert_eq!(on_white.h, pale.h, "same hue");
        assert_eq!(readable(pale, black), pale, "already readable");

        let navy = rgb_color((0, 0, 95));
        assert!(readable(navy, black).l > navy.l, "lighter on black");
    }

    #[test]
    fn named_and_fixed_colors_share_an_index() {
        assert_eq!(palette_index(TermColor::Cyan), Ok(6));
        assert_eq!(palette_index(TermColor::Fixed(6)), Ok(6));
        assert_eq!(palette_index(TermColor::BrightWhite), Ok(15));
        assert_eq!(palette_index(TermColor::RGB(1, 2, 3)), Err((1, 2, 3)));
    }
}
