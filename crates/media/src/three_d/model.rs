//! A 3D model the user brings. Its file is a stranger's: its outside is read
//! here before anything opens it, and what it is inside only Blender finds
//! out, behind the wall. What Blender tells of it is read as a stranger's
//! too.

use bardo_domain::{
    Graphics, HitGrid, MODEL_LIMITS, MODEL_PITCH, ModelFacts, ModelFormat, ModelShot,
};
use serde_json::Value;

use super::relief::{Files, light};

/// Bardo's script for a 3D model.
pub const SCRIPT: &str = include_str!("model.py");

/// Why a file is no 3D model Bardo can take.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelRefusal {
    #[error("it is larger than 200 MB")]
    TooLarge,
    /// Another format, by its usual ending where that is known.
    #[error("it is not a GLB or USDZ file")]
    OtherFormat(Option<&'static str>),
    #[error("the file is cut short or damaged")]
    Broken,
    /// It names a file or an address outside itself.
    #[error("it needs files that are not in it")]
    Outside,
    /// It needs a part of its format that Blender does not read.
    #[error("it needs {0}, which Blender does not read")]
    Needs(String),
    #[error("there is nothing in it to show")]
    Empty,
}

/// The most bytes of a file's JSON. It takes many times as much memory once
/// read, and what fills a real file is in its part of bytes.
const MOST_JSON: usize = 32 * 1024 * 1024;

/// The formats people try that Bardo does not take, by their endings.
const OTHERS: [&str; 12] = [
    "gltf", "obj", "fbx", "stl", "ply", "blend", "dae", "3ds", "usd", "usda", "usdc", "zip",
];

/// The parts of glTF that Blender reads, of those a file may say it cannot be
/// read without.
const READ: [&str; 13] = [
    "KHR_draco_mesh_compression",
    "KHR_mesh_quantization",
    "KHR_texture_transform",
    "KHR_lights_punctual",
    "KHR_materials_unlit",
    "KHR_materials_clearcoat",
    "KHR_materials_ior",
    "KHR_materials_sheen",
    "KHR_materials_specular",
    "KHR_materials_transmission",
    "KHR_materials_volume",
    "KHR_materials_emissive_strength",
    "EXT_texture_webp",
];

/// Reads the outside of a file called `name`: what format it is, or why it is
/// not taken.
pub fn check(name: &str, bytes: &[u8]) -> Result<ModelFormat, ModelRefusal> {
    if bytes.len() as u64 > MODEL_LIMITS.bytes {
        return Err(ModelRefusal::TooLarge);
    }
    let ending = name
        .rsplit_once('.')
        .map(|(_, ending)| ending.to_lowercase())
        .unwrap_or_default();
    if bytes.starts_with(b"glTF") {
        return glb(bytes).map(|()| ModelFormat::Glb);
    }
    if ending == "usdz" && bytes.starts_with(b"PK\x03\x04") {
        return usdz(bytes).map(|()| ModelFormat::Usdz);
    }
    if ending == "glb" || ending == "usdz" {
        return Err(ModelRefusal::Broken);
    }
    let known = OTHERS.into_iter().find(|other| *other == ending);
    Err(ModelRefusal::OtherFormat(known))
}

fn four(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(four.try_into().ok()?) as usize)
}

/// A binary glTF: a head, one part of JSON, and one of bytes the JSON points
/// into.
fn glb(bytes: &[u8]) -> Result<(), ModelRefusal> {
    use ModelRefusal::Broken;
    if four(bytes, 4) != Some(2) || four(bytes, 8) != Some(bytes.len()) {
        return Err(Broken);
    }
    let long = four(bytes, 12).ok_or(Broken)?;
    if bytes.get(16..20) != Some(b"JSON") || long > MOST_JSON {
        return Err(Broken);
    }
    let end = 20_usize.checked_add(long).ok_or(Broken)?;
    let json = bytes.get(20..end).ok_or(Broken)?;
    let held: Value = serde_json::from_slice(json).map_err(|_| Broken)?;
    let binary = match bytes.len() > end {
        false => 0,
        true => {
            let long = four(bytes, end).ok_or(Broken)?;
            let whole = end + 8;
            if bytes.get(end + 4..whole) != Some(b"BIN\0") || long > bytes.len() - whole {
                return Err(Broken);
            }
            long
        }
    };
    let list = |name: &str| held[name].as_array().map(Vec::as_slice).unwrap_or_default();
    if let Some(needs) = list("extensionsRequired")
        .iter()
        .filter_map(Value::as_str)
        .find(|needs| !READ.contains(needs))
    {
        // Its name is a stranger's text: no more of it than a name has.
        let plain = |letter: &char| letter.is_ascii_alphanumeric() || *letter == '_';
        return Err(ModelRefusal::Needs(
            needs.chars().filter(plain).take(60).collect(),
        ));
    }
    let outside = |one: &Value| {
        one.get("uri")
            .is_some_and(|uri| !uri.as_str().is_some_and(|uri| uri.starts_with("data:")))
    };
    if list("buffers").iter().chain(list("images")).any(outside) {
        return Err(ModelRefusal::Outside);
    }
    let number = |one: &Value, name: &str| one[name].as_u64();
    let mut lengths = Vec::new();
    for (index, buffer) in list("buffers").iter().enumerate() {
        let long = number(buffer, "byteLength").ok_or(Broken)?;
        // Only the first may be the part of bytes, with up to three more to
        // make it whole.
        let inside = index == 0 && buffer.get("uri").is_none();
        if inside && long > binary as u64 {
            return Err(Broken);
        }
        lengths.push(long);
    }
    for view in list("bufferViews") {
        let whole = number(view, "buffer")
            .and_then(|buffer| lengths.get(usize::try_from(buffer).ok()?))
            .ok_or(Broken)?;
        let from = number(view, "byteOffset").unwrap_or(0);
        let long = number(view, "byteLength").ok_or(Broken)?;
        if from.checked_add(long).is_none_or(|end| end > *whole) {
            return Err(Broken);
        }
    }
    let shows = list("meshes").iter().any(|mesh| {
        mesh["primitives"]
            .as_array()
            .is_some_and(|parts| !parts.is_empty())
    });
    match shows {
        true => Ok(()),
        false => Err(ModelRefusal::Empty),
    }
}

/// A USDZ: a zip that presses nothing, with a scene as its first file and
/// pictures and sounds after it.
fn usdz(bytes: &[u8]) -> Result<(), ModelRefusal> {
    use ModelRefusal::Broken;
    const MOST: usize = 4_096;
    let mut held = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| Broken)?;
    if held.is_empty() || held.len() > MOST {
        return Err(Broken);
    }
    let mut scene = false;
    for index in 0..held.len() {
        let one = held.by_index_raw(index).map_err(|_| Broken)?;
        if one.is_dir() {
            continue;
        }
        let name = one.name().map_err(|_| Broken)?.into_owned();
        let plain = one.compression() == zip::CompressionMethod::Stored
            && !one.encrypted()
            && !one.is_symlink()
            && one.size() == one.compressed_size();
        let inside = !name.starts_with(['/', '\\'])
            && !name.contains([':', '\\', '\0'])
            && name.split('/').all(|part| part != "..");
        if !plain || !inside {
            return Err(Broken);
        }
        let ending = name
            .rsplit_once('.')
            .map(|(_, ending)| ending.to_lowercase())
            .unwrap_or_default();
        scene |= matches!(ending.as_str(), "usd" | "usda" | "usdc");
        let known = matches!(
            ending.as_str(),
            "usd"
                | "usda"
                | "usdc"
                | "png"
                | "jpg"
                | "jpeg"
                | "exr"
                | "avif"
                | "m4a"
                | "mp3"
                | "wav"
        );
        if !known {
            return Err(Broken);
        }
    }
    match scene {
        true => Ok(()),
        false => Err(ModelRefusal::Empty),
    }
}

/// What the script reads for `moves`, a turn in degrees and a distance for
/// each frame ([`ModelShot::moves`]). With `hits` it tells what lies under
/// each place of the first.
pub fn files(
    shot: &ModelShot,
    file: Vec<u8>,
    graphics: &Graphics,
    size: (u32, u32),
    moves: &[(f64, f64)],
    hits: bool,
) -> Files {
    let name = match shot.file.format {
        ModelFormat::Glb => "model.glb",
        ModelFormat::Usdz => "model.usdz",
    };
    let (wide, tall) = bardo_domain::frame_halves(size);
    let told = serde_json::json!({
        "file": name,
        "pitch": MODEL_PITCH,
        "halves": [wide, tall],
        "light": shot.light.code(),
        "ground": shot.ground,
        "colour": light(graphics.colours.ground),
        "hits": hits,
    });
    let moves = moves
        .iter()
        .flat_map(|(turn, near)| [turn.to_radians() as f32, *near as f32])
        .flat_map(f32::to_le_bytes)
        .collect();
    vec![
        (name, file),
        ("shot.json", told.to_string().into_bytes()),
        ("moves.bin", moves),
    ]
}

/// What the script told of the file; `None` for what it would not say.
pub fn facts(told: &[String]) -> Option<ModelFacts> {
    let line = told.iter().find_map(|line| line.strip_prefix("model "))?;
    let numbers: Vec<u64> = line
        .split(' ')
        .map(|number| number.parse().ok())
        .collect::<Option<_>>()?;
    let [triangles, across, deep, high, distance] = numbers.try_into().ok()?;
    let distance = u32::try_from(distance).ok()?;
    (1_000..=1_000_000)
        .contains(&distance)
        .then_some(ModelFacts {
            triangles,
            size_mm: [across, deep, high],
            distance,
        })
}

/// What lies under each place of the picture, as the script told it.
pub fn hits(told: &[String]) -> Option<HitGrid> {
    let sides = told.iter().find_map(|line| line.strip_prefix("hits "))?;
    let (columns, rows) = sides.split_once(' ')?;
    let (columns, rows) = (columns.parse().ok()?, rows.parse().ok()?);
    let place = |text: &str| -> Option<Option<[i16; 3]>> {
        if text == "-" {
            return Some(None);
        }
        let at: Vec<i16> = text
            .split(',')
            .map(|number| number.parse().ok())
            .collect::<Option<_>>()?;
        Some(Some(at.try_into().ok()?))
    };
    let hits = told
        .iter()
        .filter_map(|line| line.strip_prefix("row "))
        .flat_map(|row| row.split(' '))
        .map(place)
        .collect::<Option<Vec<_>>>()?;
    HitGrid::new(columns, rows, hits)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write as _;

    /// A box of 2 by 1 by 3 metres (3 up in the picture) with no pictures.
    pub(crate) fn boxed() -> Vec<u8> {
        let mut binary = Vec::new();
        for z in [-0.5_f32, 0.5] {
            for y in [0.0_f32, 3.0] {
                for x in [-1.0_f32, 1.0] {
                    for number in [x, y, z] {
                        binary.extend(number.to_le_bytes());
                    }
                }
            }
        }
        let faces: [u16; 36] = [
            0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4,
            6, 1, 3, 5, 3, 7, 5,
        ];
        binary.extend(faces.iter().flat_map(|corner| corner.to_le_bytes()));
        glb_of(
            &serde_json::json!({
                "asset": {"version": "2.0"},
                "scene": 0,
                "scenes": [{"nodes": [0]}],
                "nodes": [{"mesh": 0}],
                "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]}],
                "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [0.8, 0.1, 0.05, 1.0], "metallicFactor": 0.0}}],
                "buffers": [{"byteLength": binary.len()}],
                "bufferViews": [
                    {"buffer": 0, "byteLength": 96},
                    {"buffer": 0, "byteOffset": 96, "byteLength": 72},
                ],
                "accessors": [
                    {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
                     "min": [-1.0, 0.0, -0.5], "max": [1.0, 3.0, 0.5]},
                    {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"},
                ],
            }),
            &binary,
        )
    }

    fn glb_of(held: &Value, binary: &[u8]) -> Vec<u8> {
        let mut json = held.to_string().into_bytes();
        json.resize(json.len().next_multiple_of(4), b' ');
        let mut bytes = b"glTF".to_vec();
        let whole = 12 + 8 + json.len() + 8 + binary.len();
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend((whole as u32).to_le_bytes());
        bytes.extend((json.len() as u32).to_le_bytes());
        bytes.extend(b"JSON");
        bytes.extend(json);
        bytes.extend((binary.len() as u32).to_le_bytes());
        bytes.extend(b"BIN\0");
        bytes.extend(binary);
        bytes
    }

    fn zipped(files: &[(&str, &[u8])], method: zip::CompressionMethod) -> Vec<u8> {
        let mut to = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default().compression_method(method);
        for (name, bytes) in files {
            to.start_file(*name, options).unwrap();
            to.write_all(bytes).unwrap();
        }
        to.finish().unwrap().into_inner()
    }

    #[test]
    fn a_glb_is_read_from_outside() {
        assert_eq!(check("chair.glb", &boxed()), Ok(ModelFormat::Glb));
        // By what it is, not by its name.
        assert_eq!(check("chair.bin", &boxed()), Ok(ModelFormat::Glb));
        let mut cut = boxed();
        cut.pop();
        assert_eq!(check("chair.glb", &cut), Err(ModelRefusal::Broken));
        assert_eq!(check("chair.glb", b"solid"), Err(ModelRefusal::Broken));
        assert_eq!(check("chair.glb", b"glTF"), Err(ModelRefusal::Broken));
        // Nothing makes Bardo read text without an end.
        let long = serde_json::json!({
            "meshes": [{"primitives": [{}]}], "extras": " ".repeat(MOST_JSON),
        });
        assert_eq!(
            check("a.glb", &glb_of(&long, &[])),
            Err(ModelRefusal::Broken)
        );
        let far = serde_json::json!({
            "meshes": [{"primitives": [{}]}],
            "buffers": [{"byteLength": 4}],
            "bufferViews": [{"buffer": 0, "byteOffset": u64::MAX, "byteLength": 4}],
        });
        assert_eq!(
            check("a.glb", &glb_of(&far, &[0; 4])),
            Err(ModelRefusal::Broken)
        );
    }

    #[test]
    fn a_glb_that_needs_what_is_not_in_it_is_refused() {
        for uri in [
            "wood.png",
            "https://example.com/wood.png",
            "file:///etc/passwd",
        ] {
            let held = serde_json::json!({
                "meshes": [{"primitives": [{}]}], "images": [{"uri": uri}],
            });
            assert_eq!(
                check("a.glb", &glb_of(&held, &[])),
                Err(ModelRefusal::Outside)
            );
        }
        let held = serde_json::json!({
            "meshes": [{"primitives": [{}]}],
            "extensionsRequired": ["KHR_mesh_quantization", "EXT_meshopt_compression"],
        });
        assert_eq!(
            check("a.glb", &glb_of(&held, &[])),
            Err(ModelRefusal::Needs("EXT_meshopt_compression".to_owned()))
        );
        let empty = serde_json::json!({"scenes": [{}]});
        assert_eq!(
            check("a.glb", &glb_of(&empty, &[])),
            Err(ModelRefusal::Empty)
        );
    }

    #[test]
    fn a_usdz_is_a_plain_zip_with_a_scene() {
        use zip::CompressionMethod::{Deflated, Stored};
        let scene: &[u8] = b"#usda 1.0\n";
        let good = zipped(&[("a.usda", scene), ("wood/oak.png", scene)], Stored);
        assert_eq!(check("a.usdz", &good), Ok(ModelFormat::Usdz));
        for (files, method, why) in [
            (vec![("a.usda", scene)], Deflated, ModelRefusal::Broken),
            (vec![("../a.usda", scene)], Stored, ModelRefusal::Broken),
            (
                vec![("a.usda", scene), ("run.py", scene)],
                Stored,
                ModelRefusal::Broken,
            ),
            (vec![("oak.png", scene)], Stored, ModelRefusal::Empty),
        ] {
            let bytes = zipped(&files, method);
            assert_eq!(check("a.usdz", &bytes), Err(why), "{files:?}");
        }
        assert_eq!(
            check("a.zip", &good),
            Err(ModelRefusal::OtherFormat(Some("zip")))
        );
    }

    #[test]
    fn other_formats_are_refused_by_name() {
        for ending in ["obj", "fbx", "stl", "ply", "blend"] {
            assert_eq!(
                check(&format!("Chair.{}", ending.to_uppercase()), b"whatever"),
                Err(ModelRefusal::OtherFormat(Some(ending)))
            );
        }
        assert_eq!(check("chair", b""), Err(ModelRefusal::OtherFormat(None)));
    }

    #[test]
    fn what_blender_tells_is_read_as_a_strangers() {
        let told = |lines: &[&str]| -> Vec<String> {
            lines.iter().map(|line| (*line).to_owned()).collect()
        };
        let good = told(&[
            "model 12 2000 1000 3000 5120",
            "hits 2 1",
            "row - 10,-20,1000",
        ]);
        let read = facts(&good).unwrap();
        assert_eq!(
            (read.triangles, read.size_mm[2], read.distance),
            (12, 3_000, 5_120)
        );
        assert_eq!(hits(&good).unwrap().at(0.9, 0.5), Some([10, -20, 1_000]));
        for bad in [
            "model 12 2000 1000 3000",
            "model 12 2000 1000 3000 9",
            "model 12 -1 1000 3000 5120",
        ] {
            assert_eq!(facts(&told(&[bad])), None, "{bad}");
        }
        assert_eq!(hits(&told(&["hits 2 2", "row - -"])), None);
        assert_eq!(hits(&told(&["hits 1 1", "row 1,2,3000"])), None);
    }
}
