//! The two designs the spike draws, `comparison` and `timeline`, as the
//! study describes them: a description (what the user or the planner
//! writes), word timings (what narration gives), and a layout that turns
//! both into a display list for any time `t`. Ways 1 and 3 rasterize that
//! list frame by frame; way 2 reads the same layout once and writes it as
//! ASS events with animation tags.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Design {
    Comparison,
    Timeline,
}

impl Design {
    pub fn name(self) -> &'static str {
        match self {
            Self::Comparison => "comparison",
            Self::Timeline => "timeline",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// 1080 × 1920.
    Portrait,
    /// 1920 × 1080.
    Landscape,
}

impl Shape {
    pub fn name(self) -> &'static str {
        match self {
            Self::Portrait => "portrait",
            Self::Landscape => "landscape",
        }
    }
    pub fn size(self) -> (u32, u32) {
        match self {
            Self::Portrait => (1080, 1920),
            Self::Landscape => (1920, 1080),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Lang {
    PtBr,
    EnUs,
}

impl Lang {
    pub fn name(self) -> &'static str {
        match self {
            Self::PtBr => "pt-BR",
            Self::EnUs => "en-US",
        }
    }
}

/// The fonts Bardo ships in `bardo-media`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontId {
    /// Anton Regular: titles and big numbers.
    Anton,
    /// Poppins Bold: labels and small text.
    Poppins,
}

impl FontId {
    pub const ALL: [FontId; 2] = [FontId::Anton, FontId::Poppins];
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Self::Anton => include_bytes!("../../../crates/media/fonts/Anton-Regular.ttf"),
            Self::Poppins => include_bytes!("../../../crates/media/fonts/Poppins-Bold.ttf"),
        }
    }
    /// The family and boldness libass finds it by.
    pub fn ass_family(self) -> (&'static str, bool) {
        match self {
            Self::Anton => ("Anton", false),
            Self::Poppins => ("Poppins", true),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub fn with_alpha(self, alpha: f32) -> Self {
        let a = (self.3 as f32 * alpha.clamp(0.0, 1.0)).round() as u8;
        Rgba(self.0, self.1, self.2, a)
    }
}

/// The look a channel would give: colors and weights. One look for the
/// spike, in the brand's old gold on a deep blue.
pub mod look {
    use super::Rgba;
    pub const GROUND_TOP: Rgba = Rgba(0x0E, 0x17, 0x26, 255);
    pub const GROUND_BOTTOM: Rgba = Rgba(0x1E, 0x2D, 0x45, 255);
    pub const INK: Rgba = Rgba(0xF4, 0xEF, 0xE6, 255);
    pub const MUTED: Rgba = Rgba(0xA9, 0xB4, 0xC2, 255);
    pub const ACCENT: Rgba = Rgba(0xC9, 0xA2, 0x27, 255);
    pub const TRACK: Rgba = Rgba(0xFF, 0xFF, 0xFF, 28);
    pub const LINE: Rgba = Rgba(0xA9, 0xB4, 0xC2, 140);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Left,
    Center,
    Right,
}

/// One thing to draw. Coordinates in pixels of the frame, y down; a
/// text's `y` is its baseline.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// A vertical gradient over the whole frame.
    Ground { top: Rgba, bottom: Rgba },
    RoundRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        color: Rgba,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        color: Rgba,
    },
    Text {
        font: FontId,
        size: f32,
        x: f32,
        y: f32,
        anchor: Anchor,
        text: String,
        color: Rgba,
    },
}

/// When each word of the scene's sentence is spoken, in seconds from the
/// scene's start, as narration's word timings give them.
pub struct Words {
    pub starts: Vec<f64>,
}

impl Words {
    /// Turns a cue (the index of a word) into a time; no cue means the
    /// element is there from the start.
    pub fn time(&self, cue: Option<usize>) -> f64 {
        cue.and_then(|i| self.starts.get(i).copied()).unwrap_or(0.0)
    }
}

/// A sentence with uneven word timings, so entries fall between frames.
fn words(text: &'static str, seconds: f64) -> Words {
    let count = text.split_whitespace().count().max(1);
    let step = seconds * 0.85 / count as f64;
    let starts = (0..count)
        .map(|i| 0.12 + i as f64 * step + if i % 3 == 1 { 0.037 } else { 0.0 })
        .collect();
    Words { starts }
}

pub struct Item {
    pub label: &'static str,
    pub value: f64,
    pub cue: Option<usize>,
}

pub struct Event {
    pub when: &'static str,
    pub label: &'static str,
    pub cue: Option<usize>,
}

/// A description, version 1 in the study's words, with the samples' text.
pub enum Description {
    Comparison {
        title: &'static str,
        unit: &'static str,
        items: Vec<Item>,
        footnote: &'static str,
    },
    Timeline {
        title: &'static str,
        events: Vec<Event>,
        footnote: &'static str,
    },
}

pub struct Sample {
    pub description: Description,
    pub words: Words,
    pub lang: Lang,
}

/// The samples. The numbers are illustrative; the text carries the
/// accents and signs a pt-BR or en-US channel writes.
pub fn sample(design: Design, lang: Lang, seconds: f64) -> Sample {
    let (description, sentence) = match (design, lang) {
        (Design::Comparison, Lang::PtBr) => (
            Description::Comparison {
                title: "Até onde as sondas já chegaram",
                unit: "bilhões de km",
                items: vec![
                    Item {
                        label: "Voyager 1",
                        value: 25.1,
                        cue: Some(3),
                    },
                    Item {
                        label: "Voyager 2",
                        value: 21.0,
                        cue: Some(6),
                    },
                    Item {
                        label: "Pioneer 10",
                        value: 20.4,
                        cue: Some(9),
                    },
                    Item {
                        label: "New Horizons — Plutão",
                        value: 9.4,
                        cue: Some(12),
                    },
                ],
                footnote: "Distâncias aproximadas · ação, coração, ênfase, à, ü",
            },
            "A Voyager um está mais longe, a Voyager dois vem atrás, a Pioneer dez em seguida e a New Horizons por último",
        ),
        (Design::Comparison, Lang::EnUs) => (
            Description::Comparison {
                title: "How far the probes have travelled",
                unit: "billion km",
                items: vec![
                    Item {
                        label: "Voyager 1",
                        value: 25.1,
                        cue: Some(3),
                    },
                    Item {
                        label: "Voyager 2",
                        value: 21.0,
                        cue: Some(6),
                    },
                    Item {
                        label: "Pioneer 10",
                        value: 20.4,
                        cue: Some(9),
                    },
                    Item {
                        label: "New Horizons — Pluto",
                        value: 9.4,
                        cue: Some(12),
                    },
                ],
                footnote: "Approximate distances · “quotes”, café, naïve, 1,234.5",
            },
            "Voyager one is the farthest, Voyager two comes next, then Pioneer ten and New Horizons is the last of them",
        ),
        (Design::Timeline, Lang::PtBr) => (
            Description::Timeline {
                title: "A viagem das Voyager",
                events: vec![
                    Event {
                        when: "1977",
                        label: "Lançamento",
                        cue: Some(1),
                    },
                    Event {
                        when: "1979",
                        label: "Júpiter",
                        cue: Some(4),
                    },
                    Event {
                        when: "1981",
                        label: "Saturno",
                        cue: Some(6),
                    },
                    Event {
                        when: "1986",
                        label: "Urano",
                        cue: Some(8),
                    },
                    Event {
                        when: "1989",
                        label: "Netuno",
                        cue: Some(10),
                    },
                    Event {
                        when: "2012",
                        label: "Espaço interestelar",
                        cue: Some(13),
                    },
                ],
                footnote: "Missão em operação · São João, Ação, Ênfase",
            },
            "Lançadas em setenta e sete passaram por Júpiter Saturno Urano Netuno e chegaram ao espaço interestelar em doze",
        ),
        (Design::Timeline, Lang::EnUs) => (
            Description::Timeline {
                title: "The Voyagers' journey",
                events: vec![
                    Event {
                        when: "1977",
                        label: "Launch",
                        cue: Some(1),
                    },
                    Event {
                        when: "1979",
                        label: "Jupiter",
                        cue: Some(4),
                    },
                    Event {
                        when: "1981",
                        label: "Saturn",
                        cue: Some(6),
                    },
                    Event {
                        when: "1986",
                        label: "Uranus",
                        cue: Some(8),
                    },
                    Event {
                        when: "1989",
                        label: "Neptune",
                        cue: Some(10),
                    },
                    Event {
                        when: "2012",
                        label: "Interstellar space",
                        cue: Some(13),
                    },
                ],
                footnote: "Mission still running · naïve café, “quoted”",
            },
            "Launched in seventy seven they passed Jupiter then Saturn then Uranus then Neptune and reached interstellar space in twelve",
        ),
    };
    Sample {
        description,
        words: words(sentence, seconds),
        lang,
    }
}

/// How long an element takes to come in.
pub const ENTER: f64 = 0.45;
/// How long a bar takes to grow and its number to count.
pub const GROW: f64 = 0.8;

/// 0 before `start`, 1 after `start + span`, eased out (cubic) between.
pub fn ease_out(t: f64, start: f64, span: f64) -> f64 {
    let x = ((t - start) / span).clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// 0 before `start`, 1 after `start + span`, past 1 (about 10%) on the
/// way: an ease-out-back.
pub fn back_out(t: f64, start: f64, span: f64) -> f64 {
    let x = ((t - start) / span).clamp(0.0, 1.0);
    let (c1, c3) = (1.701_58, 2.701_58);
    (1.0 + c3 * (x - 1.0).powi(3) + c1 * (x - 1.0).powi(2)).max(0.0)
}

/// Formats a number as the language writes it, with one decimal.
pub fn number(value: f64, lang: Lang) -> String {
    let text = format!("{value:.1}");
    match lang {
        Lang::PtBr => text.replace('.', ","),
        Lang::EnUs => text,
    }
}

/// Measures text: the width in pixels of `text` in `font` at `size`.
pub trait Measure {
    fn width(&mut self, font: FontId, size: f32, text: &str) -> f32;
}

/// The places of a comparison's parts, fixed for the whole clip.
pub struct ComparisonLayout {
    pub title: (f32, f32, f32),
    pub footnote: (f32, f32, f32),
    pub label_size: f32,
    pub value_size: f32,
    /// Per item: label baseline, bar top-left, full bar width at its value.
    pub rows: Vec<Row>,
    pub bar_h: f32,
    pub track_w: f32,
    pub left: f32,
}

pub struct Row {
    pub label_y: f32,
    pub bar_x: f32,
    pub bar_y: f32,
    pub bar_w: f32,
}

pub struct TimelineLayout {
    pub title: (f32, f32, f32),
    pub footnote: (f32, f32, f32),
    pub vertical: bool,
    /// The line from start to end.
    pub line: (f32, f32, f32, f32),
    pub thickness: f32,
    pub dot: f32,
    pub when_size: f32,
    pub label_size: f32,
    /// Per event: the dot's centre and where its two texts go.
    pub stops: Vec<Stop>,
}

pub struct Stop {
    pub cx: f32,
    pub cy: f32,
    pub when: (f32, f32, Anchor),
    pub label: (f32, f32, Anchor),
}

/// The size of text that fits `width`, from `size` down.
fn fit(m: &mut dyn Measure, font: FontId, size: f32, text: &str, width: f32) -> f32 {
    let wide = m.width(font, size, text);
    if wide <= width {
        size
    } else {
        size * width / wide
    }
}

pub fn comparison_layout(
    m: &mut dyn Measure,
    title: &str,
    items: &[Item],
    (w, h): (u32, u32),
) -> ComparisonLayout {
    let (w, h) = (w as f32, h as f32);
    let short = w.min(h);
    let margin = short * 0.08;
    let left = margin;
    let track_w = w - 2.0 * margin;
    let title_size = fit(m, FontId::Anton, short * 0.085, title, track_w);
    let title_y = margin + title_size;
    let foot_size = short * 0.026;
    let foot_y = h - margin;
    let label_size = short * 0.036;
    let value_size = short * 0.04;
    let bar_h = short * 0.055;
    let row_h = label_size * 1.5 + bar_h + short * 0.045;
    let block = row_h * items.len() as f32;
    let top = title_y + (foot_y - foot_size * 2.0 - title_y - block) / 2.0;
    let most = items.iter().map(|i| i.value).fold(f64::MIN, f64::max);
    let rows = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let y = top + row_h * i as f32;
            Row {
                label_y: y + label_size,
                bar_x: left,
                bar_y: y + label_size * 1.5,
                // Room is left at the right for the number.
                bar_w: (track_w * 0.78) * (item.value / most) as f32,
            }
        })
        .collect();
    ComparisonLayout {
        title: (left, title_y, title_size),
        footnote: (left, foot_y, foot_size),
        label_size,
        value_size,
        rows,
        bar_h,
        track_w,
        left,
    }
}

pub fn timeline_layout(
    m: &mut dyn Measure,
    title: &str,
    events: &[Event],
    (w, h): (u32, u32),
) -> TimelineLayout {
    let (wf, hf) = (w as f32, h as f32);
    let short = wf.min(hf);
    let margin = short * 0.08;
    let title_size = fit(m, FontId::Anton, short * 0.085, title, wf - 2.0 * margin);
    let title_y = margin + title_size;
    let foot_size = short * 0.026;
    let foot_y = hf - margin;
    let vertical = hf > wf;
    let n = events.len().max(2) as f32;
    let thickness = short * 0.008;
    let dot = short * 0.018;
    let when_size = short * 0.05;
    let label_size = short * 0.032;
    let (line, stops) = if vertical {
        let x = wf * 0.30;
        let (y0, y1) = (
            title_y + short * 0.14,
            foot_y - foot_size * 2.0 - short * 0.08,
        );
        let stops = events
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let cy = y0 + (y1 - y0) * (i as f32 + 0.5) / n;
                Stop {
                    cx: x,
                    cy,
                    when: (x - dot * 2.2, cy + when_size * 0.35, Anchor::Right),
                    label: (x + dot * 2.2, cy + label_size * 0.35, Anchor::Left),
                }
            })
            .collect();
        ((x, y0, x, y1), stops)
    } else {
        let y = hf * 0.56;
        let (x0, x1) = (margin, wf - margin);
        let stops = events
            .iter()
            .enumerate()
            .map(|(i, _)| {
                let cx = x0 + (x1 - x0) * (i as f32 + 0.5) / n;
                // Labels alternate above and below so long ones never meet.
                let below = i % 2 == 1;
                let (when_y, label_y) = if below {
                    (
                        y + dot * 2.4 + when_size,
                        y + dot * 2.4 + when_size + label_size * 1.5,
                    )
                } else {
                    (y - dot * 2.4 - label_size * 1.6, y - dot * 2.4)
                };
                Stop {
                    cx,
                    cy: y,
                    when: (cx, when_y, Anchor::Center),
                    label: (cx, label_y, Anchor::Center),
                }
            })
            .collect();
        ((x0, y, x1, y), stops)
    };
    TimelineLayout {
        title: (margin, title_y, title_size),
        footnote: (margin, foot_y, foot_size),
        vertical,
        line,
        thickness,
        dot,
        when_size,
        label_size,
        stops,
    }
}

/// The frame at `t` seconds, as a display list.
pub fn frame(m: &mut dyn Measure, sample: &Sample, size: (u32, u32), t: f64) -> Vec<Op> {
    let mut ops = vec![Op::Ground {
        top: look::GROUND_TOP,
        bottom: look::GROUND_BOTTOM,
    }];
    let title_in = ease_out(t, 0.0, ENTER) as f32;
    match &sample.description {
        Description::Comparison {
            title,
            unit,
            items,
            footnote,
        } => {
            let l = comparison_layout(m, title, items, size);
            ops.push(text(
                FontId::Anton,
                l.title,
                Anchor::Left,
                title,
                look::INK.with_alpha(title_in),
                (1.0 - title_in) * l.title.2 * 0.4,
            ));
            ops.push(text(
                FontId::Poppins,
                l.footnote,
                Anchor::Left,
                footnote,
                look::MUTED.with_alpha(title_in),
                0.0,
            ));
            for (item, row) in items.iter().zip(&l.rows) {
                let start = sample.words.time(item.cue);
                let enter = ease_out(t, start, ENTER) as f32;
                let grow = ease_out(t, start, GROW);
                if enter <= 0.0 {
                    continue;
                }
                let slide = (1.0 - enter) * l.label_size;
                ops.push(text(
                    FontId::Poppins,
                    (row.bar_x, row.label_y, l.label_size),
                    Anchor::Left,
                    item.label,
                    look::INK.with_alpha(enter),
                    slide,
                ));
                ops.push(Op::RoundRect {
                    x: row.bar_x,
                    y: row.bar_y,
                    w: l.track_w * 0.78,
                    h: l.bar_h,
                    r: l.bar_h / 2.0,
                    color: look::TRACK.with_alpha(enter),
                });
                let bar_w = (row.bar_w * grow as f32).max(l.bar_h);
                ops.push(Op::RoundRect {
                    x: row.bar_x,
                    y: row.bar_y,
                    w: bar_w,
                    h: l.bar_h,
                    r: l.bar_h / 2.0,
                    color: look::ACCENT.with_alpha(enter),
                });
                let shown = format!("{} {}", number(item.value * grow, sample.lang), unit);
                let value_size = l.value_size * 0.62;
                ops.push(text(
                    FontId::Poppins,
                    (
                        row.bar_x + bar_w + l.bar_h * 0.4,
                        row.bar_y + l.bar_h * 0.5 + value_size * 0.36,
                        value_size,
                    ),
                    Anchor::Left,
                    &shown,
                    look::INK.with_alpha(enter),
                    0.0,
                ));
            }
            let _ = l.left;
        }
        Description::Timeline {
            title,
            events,
            footnote,
        } => {
            let l = timeline_layout(m, title, events, size);
            ops.push(text(
                FontId::Anton,
                l.title,
                Anchor::Left,
                title,
                look::INK.with_alpha(title_in),
                (1.0 - title_in) * l.title.2 * 0.4,
            ));
            ops.push(text(
                FontId::Poppins,
                l.footnote,
                Anchor::Left,
                footnote,
                look::MUTED.with_alpha(title_in),
                0.0,
            ));
            // The line draws itself up to the last event that has come in.
            let (x0, y0, x1, y1) = l.line;
            let last = events
                .iter()
                .enumerate()
                .filter(|(_, e)| t >= sample.words.time(e.cue))
                .map(|(i, e)| (i, ease_out(t, sample.words.time(e.cue), ENTER)))
                .next_back();
            let reach = match last {
                None => 0.0,
                Some((i, k)) => {
                    let n = events.len() as f64;
                    let prev = if i == 0 { 0.0 } else { (i as f64 + 0.5) / n };
                    let here = (i as f64 + 0.5) / n;
                    (prev + (here - prev) * k) as f32
                }
            };
            ops.push(Op::RoundRect {
                x: x0 - l.thickness / 2.0,
                y: y0 - l.thickness / 2.0,
                w: (x1 - x0) + l.thickness,
                h: (y1 - y0) + l.thickness,
                r: l.thickness / 2.0,
                color: look::TRACK,
            });
            if reach > 0.0 {
                let (w, h) = if l.vertical {
                    (l.thickness, (y1 - y0) * reach)
                } else {
                    ((x1 - x0) * reach, l.thickness)
                };
                ops.push(Op::RoundRect {
                    x: x0 - l.thickness / 2.0,
                    y: y0 - l.thickness / 2.0,
                    w: w + if l.vertical { 0.0 } else { l.thickness },
                    h: h + if l.vertical { l.thickness } else { 0.0 },
                    r: l.thickness / 2.0,
                    color: look::LINE,
                });
            }
            for (event, stop) in events.iter().zip(&l.stops) {
                let start = sample.words.time(event.cue);
                let enter = ease_out(t, start, ENTER) as f32;
                if enter <= 0.0 {
                    continue;
                }
                // The dot overshoots a little as it pops in (ease-out-back
                // on the raw progress).
                let pop = back_out(t, start, ENTER) as f32;
                ops.push(Op::Circle {
                    cx: stop.cx,
                    cy: stop.cy,
                    r: l.dot * pop,
                    color: look::ACCENT,
                });
                let slide = (1.0 - enter) * l.label_size;
                ops.push(text(
                    FontId::Anton,
                    (stop.when.0, stop.when.1, l.when_size),
                    stop.when.2,
                    event.when,
                    look::ACCENT.with_alpha(enter),
                    slide,
                ));
                ops.push(text(
                    FontId::Poppins,
                    (stop.label.0, stop.label.1, l.label_size),
                    stop.label.2,
                    event.label,
                    look::INK.with_alpha(enter),
                    slide,
                ));
            }
        }
    }
    ops
}

fn text(
    font: FontId,
    (x, y, size): (f32, f32, f32),
    anchor: Anchor,
    text: &str,
    color: Rgba,
    rise: f32,
) -> Op {
    Op::Text {
        font,
        size,
        x,
        y: y + rise,
        anchor,
        text: text.to_string(),
        color,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in measure: every letter half its size wide.
    struct Half;
    impl Measure for Half {
        fn width(&mut self, _: FontId, size: f32, text: &str) -> f32 {
            text.chars().count() as f32 * size * 0.5
        }
    }

    #[test]
    fn an_item_is_absent_before_its_word_and_whole_after_it() {
        for lang in [Lang::PtBr, Lang::EnUs] {
            let s = sample(Design::Comparison, lang, 4.0);
            let Description::Comparison { items, .. } = &s.description else {
                unreachable!()
            };
            let at = s.words.time(items[1].cue);
            let count = |t: f64| frame(&mut Half, &s, (1080, 1920), t).len();
            assert!(count(at - 0.01) < count(at + 0.01));
            assert!((ease_out(at + GROW, at, GROW) - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn every_cue_lands_inside_the_clip() {
        for design in [Design::Comparison, Design::Timeline] {
            for lang in [Lang::PtBr, Lang::EnUs] {
                let s = sample(design, lang, 4.0);
                let cues: Vec<Option<usize>> = match &s.description {
                    Description::Comparison { items, .. } => items.iter().map(|i| i.cue).collect(),
                    Description::Timeline { events, .. } => events.iter().map(|e| e.cue).collect(),
                };
                for cue in cues {
                    let i = cue.unwrap();
                    assert!(i < s.words.starts.len(), "{design:?} {lang:?} cue {i}");
                    assert!(s.words.time(cue) + ENTER < 4.0);
                }
            }
        }
    }

    #[test]
    fn a_dot_overshoots_and_settles() {
        let most = (0..=100)
            .map(|i| back_out(i as f64 / 100.0, 0.0, 1.0))
            .fold(0.0, f64::max);
        assert!(most > 1.05 && most < 1.15, "{most}");
        assert_eq!(back_out(1.0, 0.0, 1.0), 1.0);
        assert!(back_out(0.0, 0.0, 1.0).abs() < 1e-9);
    }

    #[test]
    fn numbers_are_written_as_the_language_writes_them() {
        assert_eq!(number(25.1, Lang::PtBr), "25,1");
        assert_eq!(number(25.1, Lang::EnUs), "25.1");
    }
}
