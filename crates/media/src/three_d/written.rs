//! A scene from a script a text model wrote (#736, docs/spec/3d-scenes.md
//! § *Written scene*). The script runs in the build alone, behind the wall,
//! inside Bardo's own ([`SCRIPT`]), which reads it first. Whatever comes back
//! from that run is read as a hostile script could have written it.

use std::io::Cursor;

use bardo_domain::{GraphicsColours, RgbFrame};
use image::ExtendedColorType;
use image::codecs::jpeg::JpegEncoder;

use super::relief::{Files, light};
use crate::blender::SceneFault;
use crate::ffmpeg::MediaError;

/// Bardo's script, which reads and runs the model's.
pub const SCRIPT: &str = include_str!("written.py");
/// The most characters a model's script has.
pub const MAX_SCRIPT: usize = 12_000;
/// The most triangles a scene should need.
pub const MANY_TRIANGLES: u64 = 2_000_000;
/// The longest a build should take, in seconds.
pub const LONG_BUILD: u64 = 60;
/// The most characters of an error a model is told.
const MAX_ERROR: usize = 2_000;

/// What [`SCRIPT`] reads: the model's script, when each word it waits for is
/// said, in seconds, and the channel's colours.
pub fn files(script: &str, cues: &[(u32, f64)], colours: &GraphicsColours) -> Files {
    let cues: serde_json::Map<String, serde_json::Value> = cues
        .iter()
        .map(|(word, at)| (word.to_string(), (*at).into()))
        .collect();
    let told = serde_json::json!({
        "cues": cues,
        "colours": {
            "ground": light(colours.ground),
            "ink": light(colours.ink),
            "accent": light(colours.accent),
            "muted": light(colours.muted),
        },
    });
    vec![
        ("script.py", script.as_bytes().to_vec()),
        ("told.json", told.to_string().into_bytes()),
    ]
}

/// Why `script` is not even given to Blender.
pub fn refusal(script: &str) -> Option<String> {
    let long = script.chars().count();
    if script.trim().is_empty() {
        return Some("the script is empty".to_owned());
    }
    (long > MAX_SCRIPT)
        .then(|| format!("the script has {long} characters; at most {MAX_SCRIPT} are allowed"))
}

/// What a model is told of why its script was not drawn: the last lines of
/// its error, cut short. Blender's own lines around them stay out.
pub fn reason(fault: &SceneFault) -> String {
    let SceneFault::Script(tail) = fault else {
        return fault.to_string();
    };
    let said = match tail.rsplit_once("WRONG\n") {
        Some((_, said)) => (said.lines())
            .filter(|line| *line != "the scene script was not taken")
            .filter(|line| !(line.starts_with("Blender ") && line.contains("(hash ")))
            .collect::<Vec<_>>()
            .join("\n"),
        None => tail.clone(),
    };
    let skipped = said.chars().count().saturating_sub(MAX_ERROR);
    let said: String = said.chars().skip(skipped).collect();
    match said.trim() {
        "" => "the script ended Blender without a word".to_owned(),
        said => said.to_owned(),
    }
}

/// What the run told of what it built. It is a hint: the script that ran
/// could have said it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Built {
    pub triangles: u64,
    pub seconds: u64,
}

impl Built {
    pub fn of(told: &[String]) -> Self {
        // Bardo's own lines come after all the script's.
        let last = |what: &str| {
            let said = (told.iter().rev()).find_map(|line| line.strip_prefix(what));
            said.and_then(|number| number.trim().parse().ok())
                .unwrap_or(0)
        };
        Self {
            triangles: last("triangles "),
            seconds: last("seconds "),
        }
    }
}

/// `picture` as a model gets it.
pub fn jpeg(picture: &RgbFrame) -> Result<Vec<u8>, MediaError> {
    let mut jpeg = Cursor::new(Vec::new());
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode(
            &picture.rgb,
            picture.width,
            picture.height,
            ExtendedColorType::Rgb8,
        )
        .map_err(|error| MediaError::Io(std::io::Error::other(error)))?;
    Ok(jpeg.into_inner())
}

/// How far a part of a colour may be from the picture's own before its place
/// counts as another colour, out of 255.
const ANOTHER_COLOUR: i32 = 10;

/// Whether `picture` is nearly one colour: fewer than one place in two
/// hundred is another than the middle one of its colours.
pub fn is_one_colour(picture: &RgbFrame) -> bool {
    let places = picture.rgb.as_chunks::<3>().0;
    let middle = [0, 1, 2].map(|part| {
        let mut counts = [0_usize; 256];
        for place in places {
            counts[usize::from(place[part])] += 1;
        }
        let mut seen = 0;
        let middle = counts.iter().position(|count| {
            seen += count;
            seen * 2 >= places.len()
        });
        middle.unwrap_or(0) as i32
    });
    let other = places.iter().filter(|place| {
        (0..3).any(|part| (i32::from(place[part]) - middle[part]).abs() > ANOTHER_COLOUR)
    });
    other.count() * 200 < places.len()
}

/// Whether two pictures show the same, but for the grain of the drawing.
pub fn are_the_same(one: &RgbFrame, other: &RgbFrame) -> bool {
    if (one.width, one.height) != (other.width, other.height) {
        return false;
    }
    let (one, other) = (one.rgb.as_chunks::<3>().0, other.rgb.as_chunks::<3>().0);
    let apart = one.iter().zip(other).filter(|(one, other)| {
        (0..3).any(|part| one[part].abs_diff(other[part]) > ANOTHER_COLOUR as u8)
    });
    apart.count() * 2_000 < one.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(colour: impl Fn(u32, u32) -> [u8; 3]) -> RgbFrame {
        let (width, height) = (100, 100);
        RgbFrame {
            width,
            height,
            rgb: (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .flat_map(|(x, y)| colour(x, y))
                .collect(),
        }
    }

    #[test]
    fn an_error_is_told_without_what_blender_says_around_it() {
        let fault = SceneFault::Script(
            "Read blend\nWRONG\nline 2: bpy.data.nwe()\nAttributeError: no nwe\n\
             the scene script was not taken\nBlender 5.2.6 LTS (hash 7ff built 2026)"
                .to_owned(),
        );
        assert_eq!(
            reason(&fault),
            "line 2: bpy.data.nwe()\nAttributeError: no nwe"
        );
        let long = SceneFault::Script("x".repeat(5_000) + "end");
        let told = reason(&long);
        assert_eq!(told.chars().count(), MAX_ERROR);
        assert!(told.ends_with("end"), "the last of it says most");
        assert!(!reason(&SceneFault::Script(String::new())).is_empty());
        assert_eq!(reason(&SceneFault::NoCamera), "the scene has no camera");
    }

    #[test]
    fn a_script_too_long_never_gets_to_blender() {
        assert_eq!(refusal("import bpy"), None);
        assert!(refusal("  \n").is_some());
        assert!(refusal(&"é".repeat(MAX_SCRIPT)).is_none(), "characters");
        assert!(refusal(&"a".repeat(MAX_SCRIPT + 1)).is_some());
    }

    #[test]
    fn what_was_built_is_read_from_the_last_lines() {
        let told = ["triangles 1", "nonsense", "seconds 75", "triangles 3000000"];
        let told = told.map(str::to_owned);
        let built = Built {
            triangles: 3_000_000,
            seconds: 75,
        };
        assert_eq!(Built::of(&told), built);
        assert_eq!(Built::of(&["triangles -4".to_owned()]), Built::default());
    }

    #[test]
    fn a_frame_with_nothing_in_it_is_nearly_one_colour() {
        let grain = |x: u32, y: u32| [20 + ((x * 7 + y * 3) % 5) as u8; 3];
        assert!(is_one_colour(&picture(grain)));
        let speck = |x: u32, y: u32| if x < 5 && y < 5 { [255; 3] } else { [20; 3] };
        assert!(is_one_colour(&picture(speck)), "a thing far too small");
        let thing = |x: u32, y: u32| if x < 20 && y < 20 { [90; 3] } else { [20; 3] };
        assert!(!is_one_colour(&picture(thing)));
    }

    #[test]
    fn frames_are_the_same_but_for_their_grain() {
        let at = |from: u32| {
            picture(move |x, y| match (from..from + 10).contains(&x) && y < 10 {
                true => [200; 3],
                false => [30 + ((x + y + from) % 3) as u8; 3],
            })
        };
        assert!(are_the_same(&at(10), &at(10)));
        assert!(!are_the_same(&at(10), &at(13)));
    }
}
