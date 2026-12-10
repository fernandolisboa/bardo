//! Way 2: no new dependency. The ground is drawn once as a still (with
//! tiny-skia, which the app has), and everything that moves is an ASS
//! script that libass draws inside ffmpeg: text and shapes (as ASS
//! drawings), each with its entry written as animation tags (`\move`,
//! `\t` with an acceleration, `\clip`). What tags cannot say (a number
//! that counts, a position that eases) becomes one event per frame.

use std::fmt::Write as _;

use crate::scene::{
    self, Anchor, Description, ENTER, FontId, GROW, Measure, Rgba, Sample, ease_out, look,
};

/// The advance guess of `bardo-media`'s card text, as a share of the size:
/// way 2 has no shaper, so it measures by guessing, as the app does today.
pub struct Estimate;

impl Measure for Estimate {
    fn width(&mut self, font: FontId, size: f32, text: &str) -> f32 {
        let advance = match font {
            FontId::Anton => 0.46,
            FontId::Poppins => 0.62,
        };
        text.chars().count() as f32 * size * advance
    }
}

/// A font's units per em and its Windows ascent and descent, which libass
/// takes as the "size" of a font (as VSFilter does), read from the file.
pub fn metrics(bytes: &[u8]) -> Option<(f32, f32, f32)> {
    let u16_at = |at: usize| {
        bytes
            .get(at..at + 2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
    };
    let u32_at = |at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let tables = u16_at(4)? as usize;
    let find = |tag: &[u8; 4]| {
        (0..tables).find_map(|i| {
            let record = 12 + i * 16;
            (bytes.get(record..record + 4)? == tag)
                .then(|| u32_at(record + 8).map(|o| o as usize))?
        })
    };
    let head = find(b"head")?;
    let os2 = find(b"OS/2")?;
    Some((
        u16_at(head + 18)? as f32,
        u16_at(os2 + 74)? as f32,
        u16_at(os2 + 76)? as f32,
    ))
}

/// The ASS size that draws letters of em size `size`, and how far below
/// the baseline the line box ends at that size.
fn ass_size(font: FontId, size: f32) -> (f32, f32) {
    let (upem, ascent, descent) = metrics(font.bytes()).unwrap_or((1000.0, 800.0, 200.0));
    let fs = size * (ascent + descent) / upem;
    (fs, size * descent / upem)
}

fn colour(c: Rgba) -> String {
    format!("\\1c&H{:02X}{:02X}{:02X}&", c.2, c.1, c.0)
}

/// ASS alpha is transparency: 00 opaque, FF clear.
fn alpha(a: u8) -> String {
    format!("&H{:02X}&", 255 - a)
}

fn time(seconds: f64) -> String {
    let cs = (seconds.max(0.0) * 100.0).round() as u64;
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360_000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100
    )
}

fn ms(seconds: f64) -> i64 {
    (seconds * 1000.0).round() as i64
}

/// An ease-out close to the frame ways' cubic: `\t`'s acceleration below 1
/// starts fast and slows down.
const ACCEL: f64 = 0.4;

/// Drawing coordinates in eighths of a pixel (`\p4`).
const SUB: f32 = 8.0;

fn d(v: f32) -> i64 {
    (v * SUB).round() as i64
}

fn round_rect_drawing(w: f32, h: f32, r: f32) -> String {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * 0.552_284_8;
    format!(
        "m {} 0 l {} 0 b {} 0 {} {} {} {} l {} {} b {} {} {} {} {} {} l {} {} b {} {} 0 {} 0 {} l 0 {} b 0 {} {} 0 {} 0",
        d(r),
        d(w - r),
        d(w - r + k),
        d(w),
        d(r - k),
        d(w),
        d(r),
        d(w),
        d(h - r),
        d(w),
        d(h - r + k),
        d(w - r + k),
        d(h),
        d(w - r),
        d(h),
        d(r),
        d(h),
        d(r - k),
        d(h),
        d(h - r + k),
        d(h - r),
        d(r),
        d(r - k),
        d(r - k),
        d(r),
    )
}

fn circle_drawing(r: f32) -> String {
    let k = r * 0.552_284_8;
    let c = r;
    format!(
        "m {} 0 b {} 0 {} {} {} {} b {} {} {} {} {} {} b {} {} 0 {} 0 {} b 0 {} {} 0 {} 0",
        d(c),
        d(c + k),
        d(2.0 * r),
        d(c - k),
        d(2.0 * r),
        d(c),
        d(2.0 * r),
        d(c + k),
        d(c + k),
        d(2.0 * r),
        d(c),
        d(2.0 * r),
        d(c - k),
        d(2.0 * r),
        d(c + k),
        d(c),
        d(c - k),
        d(c - k),
        d(c),
    )
}

struct Script {
    end: f64,
    body: String,
}

impl Script {
    fn event(&mut self, start: f64, end: f64, text: &str) {
        let _ = writeln!(
            self.body,
            "Dialogue: 0,{},{},Base,,0,0,0,,{}",
            time(start),
            time(end),
            text
        );
    }

    /// Text that fades and rises into place from `start`, ms-exact.
    fn entering_text(
        &mut self,
        font: FontId,
        size: f32,
        (x, y): (f32, f32),
        anchor: Anchor,
        text: &str,
        c: Rgba,
        start: f64,
        rise: f32,
    ) {
        let (fs, descent) = ass_size(font, size);
        let (family, bold) = font.ass_family();
        let an = match anchor {
            Anchor::Left => 1,
            Anchor::Center => 2,
            Anchor::Right => 3,
        };
        let (t0, t1) = (ms(start), ms(start + ENTER));
        let y = y + descent;
        let tags = format!(
            "{{\\an{an}\\fn{family}\\b{}\\fs{fs:.2}{}\\alpha&HFF&\\move({x:.1},{:.1},{x:.1},{y:.1},{t0},{t1})\\t({t0},{t1},{ACCEL},\\alpha{})}}",
            i32::from(bold),
            colour(c),
            y + rise,
            alpha(c.3),
        );
        let end = self.end;
        self.event(0.0, end, &format!("{tags}{}", escape(text)));
    }

    /// A shape drawn at `(x, y)` (its top left), fading in from `start`.
    fn shape(&mut self, (x, y): (f32, f32), drawing: &str, c: Rgba, start: f64, extra: &str) {
        let (t0, t1) = (ms(start), ms(start + ENTER));
        let tags = format!(
            "{{\\an7\\pos({x:.2},{y:.2}){}\\alpha&HFF&\\t({t0},{t1},{ACCEL},\\alpha{}){extra}\\p4}}",
            colour(c),
            alpha(c.3),
        );
        let end = self.end;
        self.event(0.0, end, &format!("{tags}{drawing}{{\\p0}}"));
    }
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('{', "\\{")
        .replace('}', "\\}")
}

/// The whole clip as one ASS script.
pub fn script(sample: &Sample, (w, h): (u32, u32), seconds: f64, fps: u32) -> String {
    let mut s = Script {
        end: seconds,
        body: String::new(),
    };
    let m = &mut Estimate;
    let frame = 1.0 / fps as f64;
    match &sample.description {
        Description::Comparison {
            title,
            unit,
            items,
            footnote,
        } => {
            let l = scene::comparison_layout(m, title, items, (w, h));
            s.entering_text(
                FontId::Anton,
                l.title.2,
                (l.title.0, l.title.1),
                Anchor::Left,
                title,
                look::INK,
                0.0,
                l.title.2 * 0.4,
            );
            s.entering_text(
                FontId::Poppins,
                l.footnote.2,
                (l.footnote.0, l.footnote.1),
                Anchor::Left,
                footnote,
                look::MUTED,
                0.0,
                0.0,
            );
            for (item, row) in items.iter().zip(&l.rows) {
                let start = sample.words.time(item.cue);
                s.entering_text(
                    FontId::Poppins,
                    l.label_size,
                    (row.bar_x, row.label_y),
                    Anchor::Left,
                    item.label,
                    look::INK,
                    start,
                    l.label_size,
                );
                let track = round_rect_drawing(l.track_w * 0.78, l.bar_h, l.bar_h / 2.0);
                s.shape((row.bar_x, row.bar_y), &track, look::TRACK, start, "");
                // The bar is drawn whole and uncovered by a growing clip.
                let full = round_rect_drawing(row.bar_w.max(l.bar_h), l.bar_h, l.bar_h / 2.0);
                let (t0, t1) = (ms(start), ms(start + GROW));
                let (x0, y0, y1) = (row.bar_x, row.bar_y, row.bar_y + l.bar_h);
                let clip = format!(
                    "\\clip({:.0},{:.0},{:.0},{:.0})\\t({t0},{t1},{ACCEL},\\clip({:.0},{:.0},{:.0},{:.0}))",
                    x0,
                    y0,
                    x0 + l.bar_h,
                    y1,
                    x0,
                    y0,
                    x0 + row.bar_w.max(l.bar_h),
                    y1
                );
                s.shape((row.bar_x, row.bar_y), &full, look::ACCENT, start, &clip);
                // The number counts and follows the bar's end: one event a frame.
                let value_size = l.value_size * 0.62;
                let (fs, descent) = ass_size(FontId::Poppins, value_size);
                let mut t = start;
                while t < seconds {
                    let next = if t < start + GROW { t + frame } else { seconds };
                    let grow = ease_out(t, start, GROW);
                    let enter = ease_out(t, start, ENTER) as f32;
                    let bar_w = (row.bar_w * grow as f32).max(l.bar_h);
                    let shown =
                        format!("{} {}", scene::number(item.value * grow, sample.lang), unit);
                    let x = row.bar_x + bar_w + l.bar_h * 0.4;
                    let y = row.bar_y + l.bar_h * 0.5 + value_size * 0.36 + descent;
                    let text = format!(
                        "{{\\an1\\fnPoppins\\b1\\fs{fs:.2}{}\\alpha{}\\pos({x:.1},{y:.1})}}{}",
                        colour(look::INK),
                        alpha((255.0 * enter).round() as u8),
                        escape(&shown)
                    );
                    s.event(t, next, &text);
                    t = next;
                }
            }
        }
        Description::Timeline {
            title,
            events,
            footnote,
        } => {
            let l = scene::timeline_layout(m, title, events, (w, h));
            s.entering_text(
                FontId::Anton,
                l.title.2,
                (l.title.0, l.title.1),
                Anchor::Left,
                title,
                look::INK,
                0.0,
                l.title.2 * 0.4,
            );
            s.entering_text(
                FontId::Poppins,
                l.footnote.2,
                (l.footnote.0, l.footnote.1),
                Anchor::Left,
                footnote,
                look::MUTED,
                0.0,
                0.0,
            );
            let (x0, y0, x1, y1) = l.line;
            let th = l.thickness;
            let (lw, lh) = (x1 - x0 + th, y1 - y0 + th);
            let line = round_rect_drawing(lw, lh, th / 2.0);
            s.shape((x0 - th / 2.0, y0 - th / 2.0), &line, look::TRACK, 0.0, "");
            // The drawn part grows by a clip that moves on at each event.
            let n = events.len() as f32;
            let reach = |k: f32| {
                if l.vertical {
                    (x0 - th, y0 - th, x1 + th, y0 + (y1 - y0) * k)
                } else {
                    (x0 - th, y0 - th, x0 + (x1 - x0) * k, y1 + th)
                }
            };
            let fmt = |(a, b, c, d): (f32, f32, f32, f32)| format!("{a:.0},{b:.0},{c:.0},{d:.0}");
            let mut clip = format!("\\clip({})", fmt(reach(0.0)));
            for (i, e) in events.iter().enumerate() {
                let t = sample.words.time(e.cue);
                let _ = write!(
                    clip,
                    "\\t({},{},{ACCEL},\\clip({}))",
                    ms(t),
                    ms(t + ENTER),
                    fmt(reach((i as f32 + 0.5) / n))
                );
            }
            s.shape(
                (x0 - th / 2.0, y0 - th / 2.0),
                &line,
                look::LINE,
                0.0,
                &clip,
            );
            for (event, stop) in events.iter().zip(&l.stops) {
                let start = sample.words.time(event.cue);
                let (t0, tm, t1) = (ms(start), ms(start + ENTER * 0.6), ms(start + ENTER));
                // The dot pops past its size and settles: two `\t`s.
                let dot = format!(
                    "{{\\an5\\pos({:.2},{:.2}){}\\fscx0\\fscy0\\t({t0},{tm},{ACCEL},\\fscx125\\fscy125)\\t({tm},{t1},\\fscx100\\fscy100)\\p4}}{}{{\\p0}}",
                    stop.cx,
                    stop.cy,
                    colour(look::ACCENT),
                    circle_drawing(l.dot)
                );
                s.event(0.0, seconds, &dot);
                s.entering_text(
                    FontId::Anton,
                    l.when_size,
                    (stop.when.0, stop.when.1),
                    stop.when.2,
                    event.when,
                    look::ACCENT,
                    start,
                    l.label_size,
                );
                s.entering_text(
                    FontId::Poppins,
                    l.label_size,
                    (stop.label.0, stop.label.1),
                    stop.label.2,
                    event.label,
                    look::INK,
                    start,
                    l.label_size,
                );
            }
        }
    }
    format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\nWrapStyle: 2\nScaledBorderAndShadow: yes\nYCbCr Matrix: None\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
         Style: Base,Poppins,40,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,0,0,7,0,0,0,1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n{}",
        s.body
    )
}

/// The still ground, drawn once, as PNG bytes.
pub fn ground_png((w, h): (u32, u32)) -> anyhow::Result<Vec<u8>> {
    use tiny_skia::{
        Color, GradientStop, LinearGradient, Paint, Pixmap, Point, Rect, SpreadMode, Transform,
    };
    let mut pixmap = Pixmap::new(w, h).ok_or_else(|| anyhow::anyhow!("no pixmap"))?;
    let c = |c: Rgba| Color::from_rgba8(c.0, c.1, c.2, c.3);
    let mut paint = Paint::default();
    if let Some(shader) = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(0.0, h as f32),
        vec![
            GradientStop::new(0.0, c(look::GROUND_TOP)),
            GradientStop::new(1.0, c(look::GROUND_BOTTOM)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        paint.shader = shader;
    }
    if let Some(rect) = Rect::from_xywh(0.0, 0.0, w as f32, h as f32) {
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
    crate::encode::png(w, h, pixmap.data())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Design, Lang, Shape};

    #[test]
    fn the_shipped_fonts_have_the_metrics_libass_reads() {
        for font in FontId::ALL {
            let (upem, ascent, descent) = metrics(font.bytes()).unwrap();
            assert!(upem >= 1000.0 && ascent > 0.0 && descent > 0.0, "{font:?}");
        }
    }

    #[test]
    fn a_script_times_entries_to_the_millisecond_and_escapes_braces() {
        let s = scene::sample(Design::Timeline, Lang::PtBr, 4.0);
        let script = script(&s, Shape::Landscape.size(), 4.0, 30);
        let Description::Timeline { events, .. } = &s.description else {
            unreachable!()
        };
        let t = ms(s.words.time(events[2].cue));
        assert!(script.contains(&format!("\\t({t},")), "{t}");
        assert_eq!(escape("a{b}"), "a\\{b\\}");
        assert_eq!(time(61.237), "0:01:01.24");
    }
}
