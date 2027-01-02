//! What no request may carry: a folder of the computer, the name of its
//! user, another provider's key, the text of another project, or where a
//! picture was taken. The run writes the texts down ([`NEVER_SENT`]), and
//! the player looks for them in each body, whole, before the log cuts it.

use std::path::Path;

use base64::Engine as _;
use memchr::memmem;
use serde_json::Value;

/// Beside the cassettes, a text on each line.
pub const NEVER_SENT: &str = "never-sent.txt";

/// What the log calls a picture that says where it was taken.
const WHERE_TAKEN: &str = "where a picture or a video was taken";

/// Which of the texts in `folder`'s list `body` holds.
pub(crate) fn held(folder: &Path, body: &[u8]) -> Vec<String> {
    let list = std::fs::read_to_string(folder.join(NEVER_SENT)).unwrap_or_default();
    let mut bytes = vec![body.to_vec()];
    if body.contains(&b'%') {
        bytes.push(unescaped(body));
    }
    if let Ok(json) = serde_json::from_slice::<Value>(body) {
        unpack(&json, &mut bytes);
    }
    let small: Vec<Vec<u8>> = bytes.iter().map(|all| all.to_ascii_lowercase()).collect();
    let mut held: Vec<String> = list
        .lines()
        .filter(|text| !text.is_empty())
        .filter(|text| small.iter().any(|all| has(all, text)))
        .map(str::to_owned)
        .collect();
    if bytes.iter().any(|all| says_where(all)) {
        held.push(WHERE_TAKEN.into());
    }
    held
}

/// The texts of a JSON body as they read, and the files in it: a path is
/// written with its `\` doubled, and a picture in base64.
fn unpack(value: &Value, to: &mut Vec<Vec<u8>>) {
    match value {
        Value::String(text) => {
            let packed = text
                .split_once(";base64,")
                .map_or(text.as_str(), |(_, packed)| packed);
            if packed.len() > 200
                && let Ok(file) = base64::engine::general_purpose::STANDARD.decode(packed)
            {
                to.push(file);
            } else {
                to.push(text.clone().into_bytes());
            }
        }
        Value::Array(all) => all.iter().for_each(|one| unpack(one, to)),
        Value::Object(fields) => fields.values().for_each(|one| unpack(one, to)),
        _ => {}
    }
}

/// A form's body with its `%5C` and the like read.
fn unescaped(body: &[u8]) -> Vec<u8> {
    let mut read = Vec::with_capacity(body.len());
    let mut at = 0;
    while let Some(&byte) = body.get(at) {
        let code = (byte == b'%')
            .then(|| std::str::from_utf8(body.get(at + 1..at + 3)?).ok())
            .flatten()
            .and_then(|two| u8::from_str_radix(two, 16).ok());
        read.push(code.unwrap_or(byte));
        at += if code.is_some() { 3 } else { 1 };
    }
    read
}

/// Where `mark` is in `bytes`, each time. A body may be a whole video, which
/// a step through its bytes takes half a minute to read in a debug build.
fn places<'a>(bytes: &'a [u8], mark: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    let finder = memmem::Finder::new(mark);
    let mut from = 0;
    std::iter::from_fn(move || {
        let at = from + finder.find(bytes.get(from..)?)?;
        from = at + 1;
        Some(at)
    })
}

/// Whether `bytes`, in small letters, hold `text`, whose case is ignored as
/// Windows does in a path. A text that starts or ends in a letter is a whole
/// word: the user may be called what another word starts with.
fn has(bytes: &[u8], text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    let text = text.as_bytes();
    let word = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_alphanumeric);
    places(bytes, text).any(|at| {
        !(word(text.first()) && at > 0 && word(bytes.get(at - 1)))
            && !(word(text.last()) && word(bytes.get(at + text.len())))
    })
}

/// Whether a picture or a video in `bytes` holds its place: the GPS entry
/// of its EXIF (JPEG, PNG or WebP), the same in XMP or packed as a PNG's
/// text, or the box a phone writes in an MP4.
fn says_where(bytes: &[u8]) -> bool {
    let after = |mark: &'static [u8], skip: usize| {
        places(bytes, mark).filter_map(move |at| bytes.get(at + mark.len() + skip..))
    };
    after(b"Exif\0\0", 0)
        .chain(after(b"eXIf", 0))
        .chain(after(b"EXIF", 4))
        .any(has_gps_entry)
        || [
            b"exif:GPSLatitude".as_slice(),
            b"Raw profile type exif",
            b"\xa9xyz",
            b"loci\0\0\0\0",
        ]
        .iter()
        .any(|mark| memmem::find(bytes, mark).is_some())
}

/// Whether the first directory of an EXIF block points at a GPS one.
fn has_gps_entry(exif: &[u8]) -> bool {
    let little = match exif.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return false,
    };
    let two = |at: usize| {
        let pair: [u8; 2] = exif.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(usize::from(if little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }))
    };
    let directory = if little {
        two(4).zip(two(6)).map(|(low, high)| low | high << 16)
    } else {
        two(6).zip(two(4)).map(|(low, high)| low | high << 16)
    };
    let Some(directory) = directory else {
        return false;
    };
    let entries = two(directory).unwrap_or_default();
    (0..entries).any(|n| two(directory + 2 + n * 12) == Some(0x8825))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXIF: &[u8] = b"\xff\xd8\xff\xe1\0\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x25\x88\x04\0\x01\0\0\0\x1a\0\0\0\0\0\0\0";

    fn found(body: &[u8]) -> Vec<String> {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(
            folder.path().join(NEVER_SENT),
            "C:\\Users\\ana\ne2e-gemini-key-\n",
        )
        .unwrap();
        held(folder.path(), body)
    }

    #[test]
    fn a_path_and_a_key_are_found_however_the_body_is_written() {
        assert_eq!(
            found(br#"{"a":[{"text":"see c:\\users\\Ana\\x.png"}]}"#),
            ["C:\\Users\\ana"]
        );
        assert_eq!(found(b"name=e2e-gemini-key-1"), ["e2e-gemini-key-"]);
        assert_eq!(
            found(b"file=C%3A%5CUsers%5Cana%5Cx.png"),
            ["C:\\Users\\ana"]
        );
        assert!(found(br#"{"text":"a script"}"#).is_empty());
        assert!(found(br#"{"text":"c:\\users\\anabel\\x.png"}"#).is_empty());
    }

    #[test]
    fn a_picture_that_says_where_it_was_taken_is_found_in_base64_too() {
        assert_eq!(found(EXIF), [WHERE_TAKEN]);
        let mut long = EXIF.to_vec();
        long.extend([0; 200]);
        let packed = base64::engine::general_purpose::STANDARD.encode(&long);
        let body = serde_json::json!({ "data": packed }).to_string();
        assert_eq!(found(body.as_bytes()), [WHERE_TAKEN]);
        assert_eq!(found(b"\0\0\0\x20loci\0\0\0\0\x15\xc7"), [WHERE_TAKEN]);
        // Turned by its EXIF, with no place in it.
        let mut turned = long;
        let at = has_at(&turned, b"\x25\x88");
        turned[at..at + 2].copy_from_slice(&[0x12, 0x01]);
        assert!(found(&turned).is_empty());
    }

    /// A network gets a video in one body: the wait for it to leave is the
    /// journey's too.
    #[test]
    fn a_whole_video_is_read_at_once() {
        let video: Vec<u8> = (0..8_000_000_u32)
            .map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let mut held = video.clone();
        held.extend(b" C:\\Users\\Ana\\x.mp4");
        let started = std::time::Instant::now();
        assert!(found(&video).is_empty());
        assert_eq!(found(&held), ["C:\\Users\\ana"]);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(8),
            "took {:?}",
            started.elapsed()
        );
    }

    fn has_at(bytes: &[u8], mark: &[u8]) -> usize {
        bytes.windows(mark.len()).position(|at| at == mark).unwrap()
    }
}
