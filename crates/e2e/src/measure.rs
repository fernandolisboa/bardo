//! What a rendered file holds, for someone who can neither play nor hear
//! it: `bardo-e2e measure <pattern> <folder> [<from>-<to>]` writes, for
//! each file, its sound as a wave and as a spectrum, its pictures on one
//! sheet, the one in the middle whole and close, and a text with its size,
//! the loudness, the peak, the silences, the loudest jump between two
//! samples and, for a film that flashes and claps at every second, how far
//! apart each flash and its clap are.
//!
//! Measured with the bundled ffmpeg, no part of Bardo: a wrong figure of
//! Bardo's would otherwise prove itself.

use std::path::Path;
use std::process::Command;

use anyhow::{Context as _, anyhow, bail};
use serde_json::{Value, json};

use crate::files::find;

/// Samples of the sound read for clicks and claps, a second.
const RATE: usize = 48_000;
/// Pictures read for flashes, a second.
const FRAMES: usize = 60;

pub fn measure(pattern: &str, folder: &Path, stretch: Option<&str>) -> anyhow::Result<Value> {
    let files = find(pattern)?;
    if files.is_empty() {
        bail!("no file {pattern}");
    }
    let stretch = stretch
        .map(|text| -> anyhow::Result<(f64, f64)> {
            let (from, to) = text.split_once('-').context("a stretch is <from>-<to>")?;
            Ok((from.parse()?, to.parse()?))
        })
        .transpose()?;
    std::fs::create_dir_all(folder)?;
    let ffmpeg = bardo_media::ffmpeg::Ffmpeg::locate()
        .map_err(|error| anyhow!("the bundled ffmpeg: {error:?}"))?
        .ffmpeg_path()
        .to_path_buf();
    let mut measured = Vec::new();
    for (n, file) in files.iter().enumerate() {
        let plain: String = (file
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .chars())
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
        let name = folder.join(format!("{:02}-{plain}", n + 1));
        measured.push(one(&ffmpeg, file, &name, stretch)?);
    }
    Ok(json!(measured))
}

/// Each voice made for a highlight that `pattern` names, beside the one it
/// was filmed with: where the two are the same sample by sample and where
/// they are not, in a text and as three waves (as filmed, as made, and the
/// one less the other).
pub fn voices(pattern: &str, folder: &Path) -> anyhow::Result<Value> {
    std::fs::create_dir_all(folder)?;
    let ffmpeg = bardo_media::ffmpeg::Ffmpeg::locate()
        .map_err(|error| anyhow!("the bundled ffmpeg: {error:?}"))?
        .ffmpeg_path()
        .to_path_buf();
    let mut compared = Vec::new();
    for made in find(pattern)? {
        let name = made.file_name().unwrap_or_default().to_string_lossy();
        let Some((filmed, _)) = name.split_once("-voice-") else {
            continue;
        };
        let filmed = made.with_file_name(format!("{filmed}.flac"));
        let samples = |file: &Path| -> anyhow::Result<Vec<i16>> {
            let how = ["-map", "0:a:0", "-ac", "1", "-f", "s16le", "-"];
            let (bytes, _) = read(&ffmpeg, file, None, &how)?;
            Ok(bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|two| i16::from_le_bytes(*two))
                .collect())
        };
        let (one, other) = (samples(&filmed)?, samples(&made)?);
        let mut text = format!(
            "A highlight's voice as filmed and as made, of {} and {} samples.\n",
            one.len(),
            other.len()
        );
        let apart = apart(&one, &other);
        for [from, to] in &apart {
            text += &format!("Not the same from {from:.2} to {to:.2} s\n");
        }
        text += if apart.is_empty() {
            "The two are the same, sample by sample.\n"
        } else {
            "Everywhere else the two are the same, sample by sample.\n"
        };
        let out = folder.join(format!("{:02}", compared.len() + 1));
        std::fs::write(format!("{}-voices.txt", out.display()), text)?;
        let wave = "showwavespic=s=1600x200:split_channels=0";
        let made_by = Command::new(&ffmpeg)
            .args(["-y", "-hide_banner", "-nostats", "-i"])
            .arg(&filmed)
            .arg("-i")
            .arg(&made)
            .arg("-filter_complex")
            .arg(format!(
                "[0:a]asplit[a][a2];[1:a]asplit[b][b2];\
                 [a2][b2]amix=inputs=2:weights=1 -1:normalize=0[less];\
                 [a]{wave}:colors=0x1d6fa5[one];[b]{wave}:colors=0xa5561d[two];\
                 [less]{wave}:colors=0x444444[three];[one][two][three]vstack=inputs=3[waves]"
            ))
            .args(["-map", "[waves]", "-frames:v", "1"])
            .arg(format!("{}-voices.png", out.display()))
            .output()?;
        if !made_by.status.success() {
            bail!("{}", String::from_utf8_lossy(&made_by.stderr));
        }
        compared.push(json!({ "apart": apart, "samples": [one.len(), other.len()] }));
    }
    if compared.is_empty() {
        bail!("no voice made: {pattern}");
    }
    Ok(json!(compared))
}

/// The stretches, in seconds, where two sounds differ: differences closer
/// than a tenth of a second are one.
fn apart(one: &[i16], other: &[i16]) -> Vec<[f64; 2]> {
    let mut found: Vec<[usize; 2]> = Vec::new();
    for at in 0..one.len().max(other.len()) {
        if one.get(at) == other.get(at) {
            continue;
        }
        match found.last_mut() {
            Some(last) if at - last[1] <= RATE / 10 => last[1] = at,
            _ => found.push([at, at]),
        }
    }
    found
        .iter()
        .map(|[from, to]| [*from as f64 / RATE as f64, (*to + 1) as f64 / RATE as f64])
        .collect()
}

/// Runs ffmpeg on `file`, in the stretch asked for, and gives back what it
/// wrote to its output and what it said.
fn read(
    ffmpeg: &Path,
    file: &Path,
    stretch: Option<(f64, f64)>,
    how: &[&str],
) -> anyhow::Result<(Vec<u8>, String)> {
    let mut command = Command::new(ffmpeg);
    command.args(["-y", "-hide_banner", "-nostats"]);
    if let Some((from, to)) = stretch {
        command.args(["-ss", &from.to_string(), "-t", &(to - from).to_string()]);
    }
    let output = command.arg("-i").arg(file).args(how).output()?;
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        bail!("{}: {said}", file.display());
    }
    Ok((output.stdout, said))
}

fn one(
    ffmpeg: &Path,
    file: &Path,
    name: &Path,
    stretch: Option<(f64, f64)>,
) -> anyhow::Result<Value> {
    let read = |how: &[&str]| read(ffmpeg, file, stretch, how);
    let to = |kind: &str| format!("{}-{kind}", name.display());
    let samples: Vec<f32> = read(&[
        "-map", "0:a:0?", "-vn", "-ac", "1", "-ar", "48000", "-f", "f32le", "-",
    ])
    .map(|(bytes, _)| {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|four| f32::from_le_bytes(*four))
            .collect()
    })
    .unwrap_or_default();
    let light: Vec<u8> = read(&[
        "-map",
        "0:v:0?",
        "-an",
        "-vf",
        &format!("crop=iw/2:ih/8:iw/4:ih/2-ih/8,fps={FRAMES},scale=1:1:flags=area,format=gray"),
        "-f",
        "rawvideo",
        "-",
    ])
    .map(|(bytes, _)| bytes)
    .unwrap_or_default();
    let mut text = format!(
        "{}\n",
        file.file_name().unwrap_or_default().to_string_lossy()
    );
    if let Some((from, to)) = stretch {
        text += &format!("Only its seconds {from} to {to}; the times below count from {from}.\n");
    }
    let mut out = json!({ "file": file.file_name().unwrap_or_default().to_string_lossy() });
    if samples.is_empty() {
        text += "No sound.\n";
    } else {
        let seconds = samples.len() as f64 / RATE as f64;
        text += &format!("Sound: {seconds:.3} s\n");
        let (_, said) = read(&[
            "-map",
            "0:a:0",
            "-af",
            "ebur128=peak=true,silencedetect=n=-50dB:d=1",
            "-f",
            "null",
            "-",
        ])?;
        let summary = said.rsplit("Summary:").next().unwrap_or_default();
        let figure = |label: &str| {
            summary
                .split(label)
                .nth(1)
                .and_then(|rest| rest.split_whitespace().next())
                .and_then(|figure| figure.parse::<f64>().ok())
        };
        let (loudness, peak) = (figure("I:"), figure("Peak:"));
        let said_of = |figure: Option<f64>, unit: &str| {
            figure.map_or("not measured".to_owned(), |f| format!("{f:.1} {unit}"))
        };
        text += &format!("Integrated loudness: {}\n", said_of(loudness, "LUFS"));
        text += &format!("True peak: {}\n", said_of(peak, "dBTP"));
        let silences: Vec<String> = said
            .lines()
            .filter_map(|line| line.split_once("silence_end: "))
            .filter_map(|(_, rest)| {
                let (end, lasted) = rest.split_once(" | silence_duration: ")?;
                let (end, lasted): (f64, f64) = (end.parse().ok()?, lasted.trim().parse().ok()?);
                Some(format!("{:.2} to {end:.2}", end - lasted))
            })
            .collect();
        text += &match &silences[..] {
            [] => "No silence of a second or more.\n".to_owned(),
            list => format!("Silences of a second or more: {}\n", list.join("; ")),
        };
        let (at, jump) = (samples.windows(2).enumerate())
            .map(|(at, two)| (at, (two[1] - two[0]).abs()))
            .fold((0, 0.), |most, one| if one.1 > most.1 { one } else { most });
        text += &format!(
            "Loudest jump between two samples: {jump:.2} of full scale, at {:.3} s\n",
            at as f64 / RATE as f64
        );
        text += "How loud each second is, dB: ";
        text += &samples
            .chunks(RATE)
            .map(|second| {
                let power = second.iter().map(|s| s * s).sum::<f32>() / second.len() as f32;
                format!("{:.0}", 10. * power.max(1e-9).log10())
            })
            .collect::<Vec<_>>()
            .join(" ");
        text += "\n";
        out["loudness"] = json!(loudness);
        out["peak"] = json!(peak);
        out["silences"] = json!(silences);
        out["jump"] = json!(jump);
        read(&[
            "-filter_complex",
            &format!(
                "[0:a:0]showwavespic=s=1600x360:split_channels=1:colors=0x1d6fa5|0xa5561d,\
                 drawgrid=w=1600/{seconds}:h=0:t=1:c=gray@0.5[wave]"
            ),
            "-map",
            "[wave]",
            "-frames:v",
            "1",
            &to("wave.png"),
        ])?;
        read(&[
            "-filter_complex",
            "[0:a:0]showspectrumpic=s=1400x400:legend=1:scale=log[spectrum]",
            "-map",
            "[spectrum]",
            "-frames:v",
            "1",
            &to("spectrum.png"),
        ])?;
    }
    if !light.is_empty() {
        let seconds = light.len() as f64 / FRAMES as f64;
        text += &format!("Picture: {seconds:.2} s\n");
        text += &format!(
            "The sheet has a picture every {:.3} s, left to right, then down.\n",
            seconds / 20.
        );
        // What the sheet is too small for: how large the picture is, one of
        // them whole, and its middle at twice its size.
        let middle = (seconds / 2.).to_string();
        // The frames up to it were read above, where a broken one fails; here
        // the reading is cut short, which ffmpeg may count as errors.
        let whole = [
            "-max_error_rate",
            "1",
            "-map",
            "0:v:0",
            "-an",
            "-ss",
            &middle,
            "-frames:v",
            "1",
        ];
        let picture = to("picture.png");
        let (_, said) = read(&[&whole[..], &[&picture]].concat())?;
        if let Some((width, height)) = size(&said) {
            text += &format!("Size: {width} x {height}\n");
            out["size"] = json!([width, height]);
        }
        text += &format!("The whole picture and its detail are of {middle} s.\n");
        let detail = [
            "-vf",
            "crop=min(iw\\,640):min(ih\\,400),scale=2*iw:2*ih:flags=neighbor",
            &to("detail.png"),
        ];
        read(&[&whole[..], &detail].concat())?;
        read(&[
            "-map",
            "0:v:0",
            "-an",
            "-vf",
            &format!(
                "fps={},scale='if(gt(iw,ih),480,-2)':'if(gt(iw,ih),-2,480)',tile=5x4:padding=6:color=gray",
                20. / seconds
            ),
            "-frames:v",
            "1",
            &to("frames.png"),
        ])?;
    }
    let (flashes, claps) = (flashes(&light), claps(&samples));
    if flashes.len() > 1 && claps.len() > 1 {
        let pairs: Vec<(f64, f64)> = flashes
            .iter()
            .filter_map(|flash| {
                let clap = claps
                    .iter()
                    .min_by(|a, b| (*a - flash).abs().total_cmp(&(*b - flash).abs()))?;
                ((clap - flash).abs() < 0.5).then_some((*flash, *clap))
            })
            .collect();
        text += "Flash and clap, seconds (apart, milliseconds):\n";
        for (flash, clap) in &pairs {
            text += &format!("  {flash:.3}  {clap:.3}  ({:+.0})\n", (clap - flash) * 1e3);
        }
        let most = pairs
            .iter()
            .map(|(flash, clap)| (clap - flash).abs())
            .fold(0., f64::max);
        text += &format!("Furthest apart: {:.0} ms\n", most * 1e3);
        out["apart_ms"] = json!((most * 1e3).round());
    }
    std::fs::write(to("measured.txt"), text)?;
    Ok(out)
}

/// How large the picture is, from what ffmpeg says of the file it reads.
fn size(said: &str) -> Option<(u32, u32)> {
    let line = said.lines().find(|line| line.contains("Video:"))?;
    line.split([' ', ',']).find_map(|word| {
        let (width, height) = word.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    })
}

/// When the middle of the picture turns white.
fn flashes(light: &[u8]) -> Vec<f64> {
    light
        .windows(2)
        .enumerate()
        .filter(|(_, two)| two[1] > 200 && two[0] <= 200)
        .map(|(at, _)| (at + 1) as f64 / FRAMES as f64)
        .collect()
}

/// When a clap starts: five milliseconds far louder than the fifty before.
fn claps(samples: &[f32]) -> Vec<f64> {
    const STEP: usize = RATE / 200;
    let loud: Vec<f32> = samples
        .chunks(STEP)
        .map(|part| part.iter().map(|s| s.abs()).fold(0., f32::max))
        .collect();
    let most = loud.iter().copied().fold(0., f32::max);
    let mut found: Vec<f64> = Vec::new();
    for (at, now) in loud.iter().enumerate().skip(1) {
        let before = &loud[at.saturating_sub(10)..at];
        let quiet = before.iter().copied().fold(0., f32::max);
        if *now > most * 0.4 && *now > quiet * 3. {
            found.push((at * STEP) as f64 / RATE as f64);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_read_from_the_stream_and_not_from_its_codec_tag() {
        let said = "  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), \
                    yuv420p(tv, bt709), 1280x720 [SAR 1:1 DAR 16:9], 6000 kb/s, 30 fps";
        assert_eq!(size(said), Some((1280, 720)));
    }

    #[test]
    fn two_sounds_are_apart_where_their_samples_are() {
        let one = vec![7; RATE];
        let mut other = one.clone();
        assert!(apart(&one, &other).is_empty());
        other[RATE / 4..RATE / 2].fill(8);
        other[RATE / 2 + 10] = 8;
        assert_eq!(apart(&one, &other), [[0.25, 0.5 + 11. / RATE as f64]]);
    }

    #[test]
    fn a_flash_and_a_clap_are_found_where_they_start() {
        let mut light = vec![10; 180];
        light[60] = 255;
        light[61] = 255;
        light[121] = 255;
        assert_eq!(flashes(&light), [1., 121. / 60.]);
        let mut samples = vec![0.01; RATE * 2];
        samples[RATE..RATE + 2_000].fill(0.8);
        assert_eq!(claps(&samples), [1.]);
    }
}
