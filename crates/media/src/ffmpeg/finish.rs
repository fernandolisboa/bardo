//! The finish's filters (#445, docs/spec/dossier.md *The finish*): fixed
//! here, applied by the render's filter graph to each clip, so the preview
//! and the render grade alike, and drawn on the guide's test card.
//!
//! A clip in any finish but *None* is **conformed** first, as it is read:
//! a frame marked interlaced is deinterlaced (`bwdif`, one frame per
//! frame; progressive frames pass untouched), and a picture of non-square
//! pixels is scaled up to square ones (`setsar=1` after), so the framing
//! crops what the viewer sees. The framing then scales and crops it to the
//! frame at the cut's frame rate, as for every clip. The finish's
//! **grade** comes after the framing, at the output's size, so its grain
//! and vignette are the same on every clip whatever its source. Its
//! softening is measured on the frame's short side, so a 540-line preview
//! softens as much of the picture as a 1080-line render; the grain stays
//! one pixel fine at every size.
//!
//! The grades use only filters of the LGPL sidecar (`eq` is GPL-only):
//! `curves` for contrast, `hue` for saturation, `colorbalance` for the
//! split, `noise` for the grain (on the luma alone, changing every frame,
//! from ffmpeg's fixed seed; `curves` and `colorbalance` work in RGB, so the
//! picture is brought back to YUV first), `gblur` to soften and
//! `vignette`.

use std::path::Path;

use bardo_domain::Finish;

use super::process;
use super::{Ffmpeg, MediaError, partial_path, path_arg, remove_partial};

/// Deinterlaces a frame marked interlaced; leaves the others as they are.
pub(super) const DEINTERLACE: &str = "bwdif=mode=send_frame:parity=auto:deint=interlaced";

/// Scales a picture of non-square pixels up to square ones, on the side
/// they are short of, to even sizes; a picture of square pixels keeps its
/// size. A picture with no aspect ratio of its own reads as square (the
/// `scale` filter's `sar` is 1 then).
const SQUARE_PIXELS: &str = "scale=w='if(eq(sar,1),iw,trunc(iw*max(sar,1)/2)*2)':\
     h='if(eq(sar,1),ih,trunc(ih/min(sar,1)/2)*2)':flags=bicubic,setsar=1";

/// A light lift of contrast: shadows a little deeper, highlights a little
/// brighter.
const LIGHT_CONTRAST: &str = "curves=all='0/0 0.25/0.23 0.75/0.77 1/1'";

/// Fine grain on the luma, changing every frame. `noise` also takes RGB,
/// where its first plane is green: the picture is made YUV first, so the
/// grain stays grey.
const FINE_GRAIN: &str = "format=yuv420p,noise=c0s=7:c0f=t";

/// The conform's filters for a clip read from a video file, before its
/// framing; `None` when `finish` does not conform.
pub(super) fn conform_video(finish: Finish) -> Option<String> {
    finish
        .conforms()
        .then(|| format!("{DEINTERLACE},{SQUARE_PIXELS}"))
}

/// The conform's filters for a still, before its framing: a picture has
/// no fields.
pub(super) fn conform_still(finish: Finish) -> Option<&'static str> {
    finish.conforms().then_some(SQUARE_PIXELS)
}

/// The grade of `finish`, after the framing, for a frame whose short side
/// is `short_side` pixels; `None` for a finish that does not grade.
pub(super) fn grade(finish: Finish, short_side: u32) -> Option<String> {
    match finish {
        Finish::None | Finish::Neutral => None,
        Finish::Documentary => Some(format!("{LIGHT_CONTRAST},{FINE_GRAIN}")),
        Finish::Aged => {
            // 0.7 pixels on a 1080-line frame, the same share of a smaller
            // one; never so little it does nothing.
            let sigma = (0.7 * f64::from(short_side) / 1080.0).max(0.2);
            Some(format!(
                "hue=s=0.6,gblur=sigma={sigma:.2},format=yuv420p,noise=c0s=10:c0f=t,\
                 vignette=angle=PI/10"
            ))
        }
        Finish::Cinematic => Some(
            "curves=all='0/0 0.25/0.21 0.75/0.79 1/1',\
             colorbalance=rs=-0.04:bs=0.06:rh=0.06:bh=-0.04"
                .to_owned(),
        ),
        Finish::Vivid => Some("curves=all='0/0 0.25/0.22 0.75/0.78 1/1',hue=s=1.3".to_owned()),
    }
}

/// The test card's size: a 16:9 picture, which a 9:16 frame crops from
/// the middle.
pub const TEST_CARD: (u32, u32) = (1280, 720);

impl Ffmpeg {
    /// Draws the finishes' test card as a PNG at `destination`: a sky
    /// going from warm to cool (smooth tones, where grain and a vignette
    /// show), a skin-coloured patch, fine detail (where softening shows),
    /// and the HD colour bars with their grey steps (saturation, contrast
    /// and the split of shadows and highlights).
    pub fn draw_test_card(&self, destination: &Path) -> Result<(), MediaError> {
        let (width, height) = TEST_CARD;
        let sky = height * 2 / 3;
        let bars = height - sky;
        let graph = format!(
            "gradients=s={width}x{height}:c0=0xF2A65A:c1=0x3B6FB6:x0={half}:y0=0:x1={half}:\
             y1={sky}:nb_colors=2:speed=0:d=1:r=1[sky];\
             smptehdbars=s={width}x{bars}:d=1:r=1[bars];\
             color=c=0xC68E6E:s={patch}x{patch}:d=1:r=1[skin];\
             testsrc2=s={detail_w}x{detail_h}:d=1:r=1[detail];\
             [sky][bars]overlay=0:{sky}[a];[a][skin]overlay={skin_x}:{patch_y}[b];\
             [b][detail]overlay={detail_x}:{patch_y},format=rgb24",
            half = width / 2,
            patch = height / 4,
            patch_y = height / 8,
            skin_x = width * 5 / 8,
            detail_w = width / 4,
            detail_h = height / 4,
            detail_x = width / 8,
        );
        let partial = partial_path(destination);
        let mut command = self.ffmpeg();
        command
            .args(["-y", "-f", "lavfi", "-i"])
            .arg(graph)
            .args(["-frames:v", "1", "-f", "image2", "-c:v", "png"])
            .arg(path_arg(&partial));
        match process::output(command) {
            Ok(_) => {
                std::fs::rename(&partial, destination)?;
                Ok(())
            }
            Err(error) => {
                remove_partial(&partial);
                Err(error)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_finishes_that_conform_conform() {
        assert_eq!(conform_video(Finish::None), None);
        assert_eq!(conform_still(Finish::None), None);
        for finish in Finish::ALL.into_iter().filter(|finish| finish.conforms()) {
            let video = conform_video(finish).unwrap();
            assert!(video.starts_with("bwdif="), "{video}");
            assert!(video.ends_with("setsar=1"), "{video}");
            // A still has no fields to weave.
            assert!(!conform_still(finish).unwrap().contains("bwdif"));
        }
    }

    #[test]
    fn only_finishes_that_grade_have_a_grade() {
        for finish in Finish::ALL {
            assert_eq!(grade(finish, 1080).is_some(), finish.grades(), "{finish}");
        }
    }

    #[test]
    fn grain_is_added_in_yuv_and_softening_follows_the_frame() {
        for finish in Finish::ALL {
            let filters = grade(finish, 1080).unwrap_or_default();
            if let Some(at) = filters.find("noise=") {
                assert!(filters[..at].ends_with("format=yuv420p,"), "{filters}");
            }
        }
        let aged = |short| grade(Finish::Aged, short).unwrap();
        assert!(aged(1080).contains("gblur=sigma=0.70,"), "{}", aged(1080));
        assert!(aged(540).contains("gblur=sigma=0.35,"), "{}", aged(540));
        assert!(aged(100).contains("gblur=sigma=0.20,"), "{}", aged(100));
    }

    #[test]
    fn the_grades_keep_to_the_lgpl_sidecar() {
        for finish in Finish::ALL {
            let filters = grade(finish, 1080).unwrap_or_default();
            assert!(!filters.contains("eq="), "{finish}: eq is GPL-only");
        }
    }
}
