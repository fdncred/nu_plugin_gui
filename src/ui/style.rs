//! Colors, sizes and other small look-and-feel decisions.

use std::ops::Range;

use gpui::component::Theme;
use gpui::{
    FontStyle, FontWeight, HighlightStyle, Hsla, Rgba, StrikethroughStyle, StyledText,
    UnderlineStyle, px, rgb,
};

use crate::model::Session;
use crate::model::ansi;
use crate::model::color::{ThemeColorName, WidgetColor};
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

/// A `gui color` value as the color picker takes it.
///
/// The picker shows its color's hex with each channel cut down to a whole
/// byte, so a channel exactly on a byte can come out one lower after the
/// trip through HSL. Each channel sits a quarter of a step above its byte
/// instead, which both that and [`hex_of`]'s rounding read as the byte.
///
/// # Returns
///
/// The color, or `None` when `hex` isn't `#rgb`, `#rrggbb` or `#rrggbbaa`.
pub fn hex_color(hex: &str) -> Option<Hsla> {
    let hex = crate::model::pickers::hex(hex)?;
    let byte = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
    let channel = |at: usize| byte(at).map(|b| (f32::from(b) + 0.25) / 255.0);
    let alpha = match hex.len() {
        // Opaque must be exactly 1, or the picker shows an alpha byte.
        7 => 1.0,
        _ => channel(7)?,
    };
    Some(Hsla::from(Rgba {
        r: channel(1)?,
        g: channel(3)?,
        b: channel(5)?,
        a: alpha,
    }))
}

/// A picked color as `gui color` holds it. Each channel is rounded, as the
/// picker's own hex field rounds it, so a typed hex or a palette swatch
/// reads back as written, and so does a color read with [`hex_color`].
pub fn hex_of(color: Hsla) -> String {
    let rgba = Rgba::from(color);
    let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u8;
    let text = format!(
        "#{:02x}{:02x}{:02x}{:02x}",
        byte(rgba.r),
        byte(rgba.g),
        byte(rgba.b),
        byte(rgba.a)
    );
    crate::model::pickers::hex(&text).unwrap_or(text)
}

/// The color to hand the picker back after a pick, so its closed field
/// shows the hex the value holds. That field cuts each channel down to a
/// byte, so a color exactly on its bytes, as a palette swatch or a typed
/// hex is, can show one lower; [`hex_color`] builds the same color a
/// quarter step up.
///
/// # Returns
///
/// The color to set, or `None` when the picked color is off its bytes, as
/// a slider drag leaves it, or gray, whose hue a drag still needs.
pub fn repicked(color: Hsla) -> Option<Hsla> {
    let rgba = Rgba::from(color);
    let on_byte = |channel: f32| {
        let scaled = channel * 255.0;
        (scaled - scaled.round()).abs() < 1e-3
    };
    if color.s == 0.0 || ![rgba.r, rgba.g, rgba.b].into_iter().all(on_byte) {
        return None;
    }
    hex_color(&hex_of(color))
}

/// A `--color` in the window's theme.
pub fn color(color: WidgetColor, theme: &Theme) -> Hsla {
    match color {
        WidgetColor::Rgb(n) => rgb(n).into(),
        WidgetColor::Theme(name) => match name {
            ThemeColorName::Red => theme.red,
            ThemeColorName::Green => theme.green,
            ThemeColorName::Blue => theme.blue,
            ThemeColorName::Yellow => theme.yellow,
            ThemeColorName::Magenta => theme.magenta,
            ThemeColorName::Cyan => theme.cyan,
            ThemeColorName::Primary => theme.primary,
            ThemeColorName::Danger => theme.danger,
            ThemeColorName::Success => theme.success,
            ThemeColorName::Warning => theme.warning,
            ThemeColorName::Info => theme.info,
            ThemeColorName::Muted => theme.muted_foreground,
            ThemeColorName::Foreground => theme.foreground,
            ThemeColorName::White => gpui::white(),
            ThemeColorName::Black => gpui::black(),
        },
    }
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

/// The height of a table row for text `font_size` pixels high: 32 at the
/// default 16, as gpui-component draws it, and in proportion otherwise, so
/// a bigger font doesn't cut the text off.
pub fn table_row_height(font_size: f32) -> f32 {
    (font_size * 2.0).round().max(26.0)
}

/// How much a dim (SGR 2) run fades, as fffinder draws it.
const DIM_FADE: f32 = 0.35;

/// The least contrast a colored run keeps against what it's drawn on, as
/// WCAG measures it (3:1 is its floor for large text). `LS_COLORS` and
/// `color_config` are usually picked for a dark terminal, and their pale
/// yellows and greens would vanish on a light window; terminals have a
/// "minimum contrast" setting for the same reason.
const MIN_CONTRAST: f32 = 3.0;

/// What colored text is drawn over, so it can be kept readable there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// The window's background: labels, logs, the status bar, previews.
    Window,
    /// A table's header row.
    TableHeader,
    /// A row of a striped table, which hovering and selecting tint.
    TableRow,
    /// A row of a list or tree, which hovering and selecting tint.
    ListRow,
}

impl Surface {
    /// Every background text on this surface can sit on, its usual one
    /// first. A row's tints are translucent, so each is laid over what is
    /// under it: luminance is measured on the color that shows.
    fn backgrounds(self, theme: &Theme) -> [Hsla; 4] {
        let colors = &theme.colors;
        let window = colors.background;
        // gpui-component draws a selected row in the active color, or in
        // the accent when the theme turns active highlighting off.
        let selected = |active: Hsla| {
            if theme.list.active_highlight {
                active
            } else {
                colors.accent
            }
        };
        match self {
            Surface::Window => [window; 4],
            Surface::TableHeader => [window.blend(colors.table).blend(colors.table_head); 4],
            Surface::TableRow => {
                let base = window.blend(colors.table);
                [
                    base,
                    base.blend(colors.table_even),
                    base.blend(colors.table_hover),
                    base.blend(selected(colors.table_active)),
                ]
            }
            Surface::ListRow => {
                let base = window.blend(colors.list);
                [
                    base,
                    base,
                    base.blend(colors.list_hover),
                    base.blend(selected(colors.list_active)),
                ]
            }
        }
    }
}

/// The backgrounds of a [`Surface`] in one theme, with their luminances
/// worked out once.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Backdrop {
    colors: [Hsla; 4],
    luminances: [f32; 4],
}

impl Backdrop {
    /// The backgrounds of `surface` in `theme`.
    pub fn new(surface: Surface, theme: &Theme) -> Self {
        Self::of(surface.backgrounds(theme))
    }

    /// The backdrop for `surface` in `theme`, kept in `cache` while the
    /// theme's colors for it stay the same. They change when the window
    /// switches between light and dark, and a widget that draws many cells
    /// works their luminances out once instead of for each cell.
    ///
    /// # Arguments
    ///
    /// * `cache` - the widget's last backdrop, `None` before its first
    /// * `surface` - what the widget's text is drawn over
    /// * `theme` - the window's theme
    ///
    /// # Returns
    ///
    /// The backdrop, which is also left in `cache`.
    pub fn cached(cache: &mut Option<Backdrop>, surface: Surface, theme: &Theme) -> Backdrop {
        let colors = surface.backgrounds(theme);
        match cache {
            Some(backdrop) if backdrop.colors == colors => *backdrop,
            _ => *cache.insert(Self::of(colors)),
        }
    }

    /// One background: what a run with a background of its own sits on.
    fn solid(color: Hsla) -> Self {
        Self::of([color; 4])
    }

    fn of(colors: [Hsla; 4]) -> Self {
        Self {
            colors,
            luminances: colors.map(luminance),
        }
    }

    /// The least contrast `color` has against any of the backgrounds.
    fn contrast(&self, color: Hsla) -> f32 {
        let lum = luminance(color);
        self.luminances
            .iter()
            .map(|behind| contrast(lum, *behind))
            .fold(f32::INFINITY, f32::min)
    }
}

/// A terminal style as GPUI draws it. The six colors from red to cyan and
/// their bright versions come from the window's theme, so text from
/// `nu-highlight` or `LS_COLORS` reads on a light window as well as a dark
/// one. Black, white, the 256-color palette and 24-bit colors keep the
/// values a terminal gives them, made lighter or darker where they would
/// fade into what they are drawn on.
///
/// # Arguments
///
/// * `style` - the terminal style: colors, bold, reverse, hidden, dim, ...
/// * `theme` - the window's theme, for the named colors
/// * `backdrop` - what the text is drawn over, unless the style gives it
///   a background of its own
///
/// # Returns
///
/// The GPUI style for the run.
///
/// # Examples
///
/// ```ignore
/// let red = TermStyle { foreground: Some(TermColor::Red), ..TermStyle::default() };
/// let backdrop = Backdrop::new(Surface::Window, theme);
/// assert_eq!(highlight(&red, theme, &backdrop).color, Some(theme.red));
/// ```
pub fn highlight(style: &TermStyle, theme: &Theme, backdrop: &Backdrop) -> HighlightStyle {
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
        color = color.map(|c| match background {
            Some(own) => readable(c, &Backdrop::solid(own)),
            None => readable(c, backdrop),
        });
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

/// [`highlight`] for every run of `spans`, drawn over the window's
/// background.
///
/// # Returns
///
/// The byte ranges of `spans`, each with its GPUI style.
pub fn highlights(spans: &Spans, theme: &Theme) -> Vec<(Range<usize>, HighlightStyle)> {
    let backdrop = Backdrop::new(Surface::Window, theme);
    spans
        .iter()
        .map(|(range, style)| (range.clone(), highlight(style, theme, &backdrop)))
        .collect()
}

/// `text` drawn in the colors its ANSI escapes ask for, without the escapes,
/// over the window's background.
///
/// # Arguments
///
/// * `text` - a label, log line or status text, which may hold escapes
/// * `theme` - the window's theme
///
/// # Returns
///
/// The text to draw: as it is when it has no escapes.
pub fn ansi_text(text: String, theme: &Theme) -> StyledText {
    match ansi::parse(&text) {
        Some(painted) => {
            let (text, spans) = painted.into_parts();
            StyledText::new(text).with_highlights(highlights(&spans, theme))
        }
        None => StyledText::new(text),
    }
}

/// A table cell whose text held ANSI escapes: each run in the colors they
/// ask for, `base` filling in what they leave unset, and the text between
/// the runs in `base`.
///
/// # Arguments
///
/// * `text` - the cell's visible text
/// * `spans` - the runs its escapes colored, in order
/// * `base` - the cell's own style (its type's color), or `None`
/// * `theme` - the window's theme
/// * `backdrop` - what the text is drawn over
///
/// # Returns
///
/// The text to draw.
pub fn painted(
    text: String,
    spans: &Spans,
    base: Option<TermStyle>,
    theme: &Theme,
    backdrop: &Backdrop,
) -> StyledText {
    let runs: Vec<_> = layered(spans, base.unwrap_or_default(), text.len())
        .into_iter()
        .map(|(range, style)| (range, highlight(&style, theme, backdrop)))
        .collect();
    StyledText::new(text).with_highlights(runs)
}

/// `spans` over `base`: the runs in order and covering `0..len`, each span
/// falling back to `base` for the colors it doesn't set.
fn layered(spans: &Spans, base: TermStyle, len: usize) -> Vec<(Range<usize>, TermStyle)> {
    let mut runs = Vec::with_capacity(spans.len() * 2 + 1);
    let mut at = 0;
    for (range, style) in spans {
        if at < range.start {
            runs.push((at..range.start, base));
        }
        let style = TermStyle {
            foreground: style.foreground.or(base.foreground),
            background: style.background.or(base.background),
            ..*style
        };
        runs.push((range.clone(), style));
        at = range.end;
    }
    if at < len {
        runs.push((at..len, base));
    }
    runs
}

/// `text` drawn plain up to byte `from` and in `style` after it: a file
/// name in its `LS_COLORS` (`from` is 0), or the value in a tree's
/// `key: value`.
///
/// # Arguments
///
/// * `text` - the cell, item or label text
/// * `from` - the byte the styled part starts at; past the end, none is
/// * `style` - the style of the rest, or `None` to draw it all plain
/// * `theme` - the window's theme
/// * `backdrop` - what the text is drawn over
///
/// # Returns
///
/// The text to draw.
pub fn styled_from(
    text: String,
    from: usize,
    style: Option<TermStyle>,
    theme: &Theme,
    backdrop: &Backdrop,
) -> StyledText {
    let rest = from.min(text.len())..text.len();
    let styled = StyledText::new(text);
    match style {
        Some(style) => styled.with_highlights([(rest, highlight(&style, theme, backdrop))]),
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
/// [`MIN_CONTRAST`] against every background of `behind`. Colors that
/// already have it are left alone.
fn readable(color: Hsla, behind: &Backdrop) -> Hsla {
    if behind.contrast(color) >= MIN_CONTRAST {
        return color;
    }
    // Away from the usual background: darker on a light one, lighter on a
    // dark one. A row's tints are near it, so the same way suits them, and
    // lightness moves luminance one way only, so a binary search finds the
    // smallest change that is enough.
    let toward = if behind.luminances[0] > 0.18 {
        0.0
    } else {
        1.0
    };
    let (mut near, mut far) = (color.l, toward);
    for _ in 0..12 {
        let mid = (near + far) / 2.0;
        if behind.contrast(Hsla { l: mid, ..color }) >= MIN_CONTRAST {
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
    fn a_cells_colors_layer_over_its_own() {
        let green = TermStyle {
            foreground: Some(TermColor::Green),
            ..TermStyle::default()
        };
        let bold = TermStyle {
            font_style: lscolors::FontStyle {
                bold: true,
                ..lscolors::FontStyle::default()
            },
            ..TermStyle::default()
        };
        let cyan = TermStyle {
            foreground: Some(TermColor::BrightCyan),
            ..TermStyle::default()
        };
        // "a " plain, "bc" bold, "d" cyan, "ef" plain.
        let runs = layered(&vec![(2..4, bold), (4..5, cyan)], green, 7);
        let bold_green = TermStyle {
            foreground: Some(TermColor::Green),
            ..bold
        };
        assert_eq!(
            runs,
            [
                (0..2, green),
                (2..4, bold_green),
                (4..5, cyan),
                (5..7, green)
            ]
        );
    }

    #[test]
    fn picked_colors_read_back_as_written() {
        for hex in [
            "#1e66f5",
            "#000000",
            "#ffffff",
            "#7f7f7f",
            "#1e66f580",
            "#010203",
        ] {
            let color = hex_color(hex).expect("a color");
            assert_eq!(hex_of(color), hex);
        }
        assert_eq!(hex_of(hex_color("#ABC").expect("a color")), "#aabbcc");
        assert_eq!(hex_color("blue"), None);
        // A swatch's green-500 sits exactly on its bytes; the closed field
        // would show it as #21C55E.
        let swatch = Hsla::from(Rgba {
            r: 34.0 / 255.0,
            g: 197.0 / 255.0,
            b: 94.0 / 255.0,
            a: 1.0,
        });
        assert_eq!(hex_of(swatch), "#22c55e");
        let shown = repicked(swatch).expect("on its bytes");
        assert_eq!(gpui::component::Colorize::to_hex(&shown), "#22C55E");
        assert_eq!(repicked(shown), None, "once is enough");
        let gray = Hsla::from(Rgba {
            r: 0.6,
            g: 0.6,
            b: 0.6,
            a: 1.0,
        });
        assert_eq!(repicked(gray), None, "a gray keeps the hue it had");
        // What the picker itself shows agrees on every byte.
        for b in 0..=255u8 {
            let hex = format!("#{b:02x}{:02x}{:02x}", 255 - b, b / 2);
            let color = hex_color(&hex).expect("a color");
            assert_eq!(hex_of(color), hex);
            let shown = gpui::component::Colorize::to_hex(&color);
            assert_eq!(shown.to_ascii_lowercase(), hex);
        }
    }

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

        let on_white = readable(pale, &Backdrop::solid(white));
        assert!(contrast(luminance(on_white), luminance(white)) >= MIN_CONTRAST);
        assert!(on_white.l < pale.l, "darker on white");
        assert_eq!(on_white.h, pale.h, "same hue");
        assert_eq!(
            readable(pale, &Backdrop::solid(black)),
            pale,
            "already readable"
        );

        let navy = rgb_color((0, 0, 95));
        assert!(
            readable(navy, &Backdrop::solid(black)).l > navy.l,
            "lighter on black"
        );
    }

    fn white_theme() -> Theme {
        let mut theme = Theme::default();
        let white = rgb_color((255, 255, 255));
        // A selected row's tint, as gpui-component's default themes have it.
        let tint = rgb_color((59, 130, 246)).alpha(0.2);
        theme.colors.background = white;
        theme.colors.foreground = rgb_color((0, 0, 0));
        theme.colors.table = white;
        theme.colors.list = white;
        theme.colors.table_active = tint;
        theme.colors.list_active = tint;
        theme.colors.accent = tint;
        theme
    }

    fn font(set: impl FnOnce(&mut lscolors::FontStyle)) -> TermStyle {
        let mut style = TermStyle::default();
        set(&mut style.font_style);
        style
    }

    #[test]
    fn reverse_swaps_hidden_hides_and_dim_fades() {
        let theme = white_theme();
        let backdrop = Backdrop::new(Surface::Window, &theme);

        let reversed = highlight(&font(|f| f.reverse = true), &theme, &backdrop);
        assert_eq!(reversed.color, Some(theme.background));
        assert_eq!(reversed.background_color, Some(theme.foreground));

        let red_hidden = TermStyle {
            foreground: Some(TermColor::Red),
            ..font(|f| f.hidden = true)
        };
        let hidden = highlight(&red_hidden, &theme, &backdrop);
        assert_eq!(hidden.color, Some(gpui::transparent_black()));

        let dim = highlight(&font(|f| f.dimmed = true), &theme, &backdrop);
        assert_eq!(dim.fade_out, Some(DIM_FADE));
        assert_eq!(dim.color, None, "no color of its own");
        let bold = highlight(&font(|f| f.bold = true), &theme, &backdrop);
        assert_eq!(bold.font_weight, Some(FontWeight::BOLD));
    }

    #[test]
    fn colors_stay_readable_on_a_selected_row() {
        let theme = white_theme();
        // A gray with 3:1 on white, and less on the blue of a selected row.
        let gray = TermStyle {
            foreground: Some(TermColor::RGB(145, 145, 145)),
            ..TermStyle::default()
        };
        let window = Backdrop::new(Surface::Window, &theme);
        let rows = Backdrop::new(Surface::TableRow, &theme);
        let on_window = highlight(&gray, &theme, &window).color.expect("colored");
        assert_eq!(on_window, rgb_color((145, 145, 145)), "already readable");
        assert!(rows.contrast(on_window) < MIN_CONTRAST);

        let on_rows = highlight(&gray, &theme, &rows).color.expect("colored");
        assert!(on_rows.l < on_window.l, "darker");
        assert!(rows.contrast(on_rows) >= MIN_CONTRAST);
        let on_list = highlight(&gray, &theme, &Backdrop::new(Surface::ListRow, &theme));
        assert_eq!(on_list.color, Some(on_rows), "lists tint the same way here");
    }

    #[test]
    fn a_cached_backdrop_follows_the_theme() {
        let mut theme = white_theme();
        let mut cache = None;
        let light = Backdrop::cached(&mut cache, Surface::TableRow, &theme);
        assert_eq!(cache, Some(light));
        assert_eq!(
            Backdrop::cached(&mut cache, Surface::TableRow, &theme),
            light
        );

        theme.colors.background = rgb_color((0, 0, 0));
        theme.colors.table = theme.colors.background;
        let dark = Backdrop::cached(&mut cache, Surface::TableRow, &theme);
        assert_ne!(dark, light);
        assert_eq!(cache, Some(dark));
    }

    #[test]
    fn table_rows_grow_with_the_font() {
        assert_eq!(table_row_height(16.0), 32.0, "gpui-component's own height");
        assert_eq!(table_row_height(24.0), 48.0);
        assert_eq!(
            table_row_height(8.0),
            26.0,
            "never shorter than its smallest"
        );
    }

    #[test]
    fn named_and_fixed_colors_share_an_index() {
        assert_eq!(palette_index(TermColor::Cyan), Ok(6));
        assert_eq!(palette_index(TermColor::Fixed(6)), Ok(6));
        assert_eq!(palette_index(TermColor::BrightWhite), Ok(15));
        assert_eq!(palette_index(TermColor::RGB(1, 2, 3)), Err((1, 2, 3)));
    }
}
