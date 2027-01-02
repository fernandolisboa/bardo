//! The final render (PRD stories 71-75): a video project's cut made into
//! one file per network account, in that account's render preset. Render
//! costs time and cannot be taken back, so it runs only after a review
//! whose quality gates say what would go wrong (CONTEXT.md).
//!
//! Quality gates are measured rules: the cut's length against the preset's
//! limit, the mix's loudness against its target, captions, framing, media
//! and encoders. They are checked here, with no provider call, so the
//! review costs nothing and works offline. A blocking gate keeps that
//! output from rendering; a warning lets the user go on.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::{
    AspectRatio, JobId, MaxDuration, Network, NetworkAccountId, PresetOverrides, ProfileId,
    RenderPreset, RenderedCut, RepositoryError, VideoCodec, VideoProjectId,
};

uuid_id!(
    /// Identifies one rendered file.
    RenderId
);

/// The true peak a render's loudness normalization keeps under, in dBTP.
/// Networks transcode uploads, and a peak under −1 dBTP survives that.
pub const TRUE_PEAK_CEILING: f64 = -1.0;

/// How far from its target a render's integrated loudness may land, in LU.
pub const LOUDNESS_TOLERANCE: f64 = 1.0;

/// A mix this far from its target (in dB either way) is flagged: the render
/// would raise noise with it, or squash it, to reach the target.
pub const LOUDNESS_GAIN_WARNING: f64 = 6.0;

/// Below this integrated loudness (LUFS) a mix counts as silent; loudness
/// normalization leaves it as it is.
pub const SILENCE: f64 = -70.0;

/// Loudness as measured (EBU R128).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeasuredLoudness {
    /// Integrated loudness, LUFS.
    pub integrated: f64,
    /// Maximum true peak, dBTP.
    pub true_peak: f64,
}

impl MeasuredLoudness {
    pub fn is_silent(&self) -> bool {
        !self.integrated.is_finite() || self.integrated < SILENCE
    }

    /// The gain, in dB, that brings this to `target` (LUFS).
    pub fn gain_to(&self, target: f64) -> f64 {
        target - self.integrated
    }

    /// Whether this landed within [`LOUDNESS_TOLERANCE`] of `target`.
    pub fn is_on_target(&self, target: f64) -> bool {
        !self.is_silent() && self.gain_to(target).abs() <= LOUDNESS_TOLERANCE
    }
}

/// One thing the review flags about a render.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gate {
    /// The cut is longer than the network takes. Blocks that output.
    TooLong { limit: MaxDuration },
    /// YouTube takes videos over 15 minutes only from accounts verified by
    /// phone; an unverified one refuses the upload.
    LongForUnverified,
    /// No encoder for the preset's codec works on this machine. Blocks
    /// that output.
    NoEncoder(VideoCodec),
    /// The cut was made in one frame shape and this output is the other:
    /// a 9:16 output takes each clip through its crop window, centered
    /// unless moved, which the user may not have looked at; a 16:9 output
    /// shows every picture whole, a tall one with bars.
    Reframed {
        cut: AspectRatio,
        output: AspectRatio,
    },
    /// Captions are turned off in the cut.
    CaptionsOff,
    /// Nothing plays under the narration, and nobody muted the music track
    /// to say so on purpose (#856, ADR-0015).
    NoMusic,
    /// Clips whose media is missing render black.
    MissingMedia(usize),
    /// The mix has no sound to speak of; it renders as it is.
    Silent,
    /// The mix is far from the target: the render changes it by `gain`
    /// decibels (positive raises it).
    LoudnessFar { gain: f64 },
    /// Reaching the target with one gain would push the peaks over the
    /// ceiling, so normalization compresses them instead.
    PeaksLimited,
    /// The value check (#473) flags this many values of the video's
    /// composed scenes: unbacked, a myth shown as fact or not in their
    /// entry. It locks nothing.
    ValuesFlagged(usize),
    /// The picture stays the same for longer than `limit` in this many
    /// stretches of the cut, `longest` at most (#475).
    StillStretches {
        count: usize,
        longest: Duration,
        limit: Duration,
    },
    /// The mouth of a character does not follow the voice in this many clips
    /// of the cut (#826): the clip or the narration was moved apart.
    MouthsApart(usize),
    /// The depth of this many stills could not be read (#480): they moved
    /// without it. Known once rendered.
    DepthLeftOut(usize),
    /// 3D scenes that show a *Quick version*, drawn at half the size (#735).
    QuickVersions(usize),
}

/// How much a gate holds a render back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum GateLevel {
    /// The user may go on.
    Warning,
    /// That output cannot be rendered.
    Blocking,
}

impl Gate {
    /// Whether it is found while rendering, so no check before says it.
    pub fn known_once_rendered(&self) -> bool {
        matches!(self, Gate::DepthLeftOut(_))
    }

    pub fn level(&self) -> GateLevel {
        match self {
            Gate::TooLong { .. } | Gate::NoEncoder(_) => GateLevel::Blocking,
            _ => GateLevel::Warning,
        }
    }

    pub fn blocks(&self) -> bool {
        self.level() == GateLevel::Blocking
    }
}

impl Gate {
    /// Whether it is about the cut itself, the same for every file.
    pub fn of_the_cut(&self) -> bool {
        matches!(
            self,
            Gate::CaptionsOff
                | Gate::NoMusic
                | Gate::MissingMedia(_)
                | Gate::Silent
                | Gate::ValuesFlagged(_)
                | Gate::StillStretches { .. }
                | Gate::MouthsApart(_)
                | Gate::DepthLeftOut(_)
                | Gate::QuickVersions(_)
        )
    }
}

/// A gate that warns, as stored.
#[derive(Serialize, Deserialize)]
#[serde(tag = "gate", rename_all = "snake_case")]
enum StoredWarning {
    LongForUnverified,
    Reframed {
        cut: String,
        output: String,
    },
    CaptionsOff,
    NoMusic,
    MissingMedia {
        clips: usize,
    },
    Silent,
    LoudnessFar {
        gain: f64,
    },
    PeaksLimited,
    ValuesFlagged {
        values: usize,
    },
    StillStretches {
        count: usize,
        longest_ms: u64,
        limit_ms: u64,
    },
    MouthsApart {
        clips: usize,
    },
    DepthLeftOut {
        stills: usize,
    },
    QuickVersions {
        scenes: usize,
    },
}

/// The warnings among `gates`, as stored: one that blocks keeps its file
/// from being rendered at all.
pub fn warnings_json(gates: &[Gate]) -> String {
    let stored: Vec<StoredWarning> = gates
        .iter()
        .filter_map(|gate| {
            Some(match *gate {
                Gate::TooLong { .. } | Gate::NoEncoder(_) => return None,
                Gate::LongForUnverified => StoredWarning::LongForUnverified,
                Gate::Reframed { cut, output } => StoredWarning::Reframed {
                    cut: cut.code().to_owned(),
                    output: output.code().to_owned(),
                },
                Gate::CaptionsOff => StoredWarning::CaptionsOff,
                Gate::NoMusic => StoredWarning::NoMusic,
                Gate::MissingMedia(clips) => StoredWarning::MissingMedia { clips },
                Gate::Silent => StoredWarning::Silent,
                Gate::LoudnessFar { gain } => StoredWarning::LoudnessFar { gain },
                Gate::PeaksLimited => StoredWarning::PeaksLimited,
                Gate::ValuesFlagged(values) => StoredWarning::ValuesFlagged { values },
                Gate::StillStretches {
                    count,
                    longest,
                    limit,
                } => StoredWarning::StillStretches {
                    count,
                    longest_ms: longest.as_millis() as u64,
                    limit_ms: limit.as_millis() as u64,
                },
                Gate::MouthsApart(clips) => StoredWarning::MouthsApart { clips },
                Gate::DepthLeftOut(stills) => StoredWarning::DepthLeftOut { stills },
                Gate::QuickVersions(scenes) => StoredWarning::QuickVersions { scenes },
            })
        })
        .collect();
    serde_json::to_string(&stored).expect("warnings become JSON")
}

/// What [`warnings_json`] stored; one that does not read is left aside.
pub fn warnings_from_json(json: &str) -> Vec<Gate> {
    let stored: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
    stored
        .into_iter()
        .filter_map(|warning| {
            Some(match serde_json::from_value(warning).ok()? {
                StoredWarning::LongForUnverified => Gate::LongForUnverified,
                StoredWarning::Reframed { cut, output } => Gate::Reframed {
                    cut: cut.parse().ok()?,
                    output: output.parse().ok()?,
                },
                StoredWarning::CaptionsOff => Gate::CaptionsOff,
                StoredWarning::NoMusic => Gate::NoMusic,
                StoredWarning::MissingMedia { clips } => Gate::MissingMedia(clips),
                StoredWarning::Silent => Gate::Silent,
                StoredWarning::LoudnessFar { gain } => Gate::LoudnessFar { gain },
                StoredWarning::PeaksLimited => Gate::PeaksLimited,
                StoredWarning::ValuesFlagged { values } => Gate::ValuesFlagged(values),
                StoredWarning::StillStretches {
                    count,
                    longest_ms,
                    limit_ms,
                } => Gate::StillStretches {
                    count,
                    longest: Duration::from_millis(longest_ms),
                    limit: Duration::from_millis(limit_ms),
                },
                StoredWarning::MouthsApart { clips } => Gate::MouthsApart(clips),
                StoredWarning::DepthLeftOut { stills } => Gate::DepthLeftOut(stills),
                StoredWarning::QuickVersions { scenes } => Gate::QuickVersions(scenes),
            })
        })
        .collect()
}

/// What the gates read about the cut, whatever the output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutFacts {
    pub duration: Duration,
    pub aspect: AspectRatio,
    pub captions_shown: bool,
    /// It has words for its captions to show: there are none where nobody
    /// speaks, nor where what is said was not read.
    pub has_captions: bool,
    /// Its narration plays with no music under it, and not on purpose
    /// ([`Timeline::lacks_music`](crate::Timeline::lacks_music)); never of a
    /// highlight, whose form asks about a soundtrack.
    pub lacks_music: bool,
    /// Video clips whose file is not in the project folder.
    pub missing_media: usize,
    /// The mix's loudness before normalization, once measured.
    pub mix: Option<MeasuredLoudness>,
}

/// The gates about the cut itself, shown once for every output.
pub fn cut_gates(cut: &CutFacts) -> Vec<Gate> {
    let mut gates = Vec::new();
    if !cut.captions_shown {
        gates.push(Gate::CaptionsOff);
    }
    if cut.lacks_music {
        gates.push(Gate::NoMusic);
    }
    if cut.missing_media > 0 {
        gates.push(Gate::MissingMedia(cut.missing_media));
    }
    if cut.mix.is_some_and(|mix| mix.is_silent()) {
        gates.push(Gate::Silent);
    }
    gates
}

/// How long a video YouTube takes from an account that is not verified.
pub const YOUTUBE_UNVERIFIED_LIMIT: Duration = Duration::from_secs(15 * 60);

/// The gates of one output for `network`: its preset against the cut.
/// `encoder_works` is `None` until the machine's encoders are known.
pub fn output_gates(
    cut: &CutFacts,
    network: Network,
    preset: &RenderPreset,
    encoder_works: Option<bool>,
) -> Vec<Gate> {
    output_gates_with_card(cut, network, preset, encoder_works, Duration::ZERO)
}

/// [`output_gates`] for an output that ends on an attribution card of
/// `card` (#442): its seconds count in the network's duration limits.
pub fn output_gates_with_card(
    cut: &CutFacts,
    network: Network,
    preset: &RenderPreset,
    encoder_works: Option<bool>,
    card: Duration,
) -> Vec<Gate> {
    let mut gates = Vec::new();
    let limit = preset.max_duration;
    let length = cut.duration + card;
    if length > Duration::from_secs(u64::from(limit.seconds())) {
        gates.push(Gate::TooLong { limit });
    } else if network == Network::YouTube && length > YOUTUBE_UNVERIFIED_LIMIT {
        gates.push(Gate::LongForUnverified);
    }
    if encoder_works == Some(false) {
        gates.push(Gate::NoEncoder(preset.codec));
    }
    if preset.aspect != cut.aspect {
        gates.push(Gate::Reframed {
            cut: cut.aspect,
            output: preset.aspect,
        });
    }
    if let Some(mix) = cut.mix.filter(|mix| !mix.is_silent()) {
        let gain = mix.gain_to(preset.loudness.lufs());
        if gain.abs() > LOUDNESS_GAIN_WARNING {
            gates.push(Gate::LoudnessFar { gain });
        }
        if mix.true_peak + gain > TRUE_PEAK_CEILING {
            gates.push(Gate::PeaksLimited);
        }
    }
    gates
}

/// A file rendered for one network account of a video project: the
/// latest one, which a new render for the same account replaces.
#[derive(Debug, Clone, PartialEq)]
pub struct Render {
    pub id: RenderId,
    pub owner: ProfileId,
    pub project: VideoProjectId,
    pub account: NetworkAccountId,
    pub network: Network,
    /// The preset it was rendered in.
    pub preset: RenderPreset,
    /// In the project folder.
    pub file: String,
    /// The encoder that made it, as ffmpeg names it.
    pub encoder: String,
    pub duration: Duration,
    pub size_bytes: u64,
    /// The file's loudness as measured after rendering; `None` for silence.
    pub loudness: Option<MeasuredLoudness>,
    /// What the cut looked like when rendered (a fingerprint of the render
    /// plan), to tell when the cut has changed since.
    pub cut: String,
    /// Where the cut's clips and narration sat when rendered
    /// (`crate::cut_timing`), to line its post's retention curve up with
    /// the cut; `None` for a file rendered before it was recorded.
    pub timing: Option<String>,
    /// What the file shows that its posts credit, and the attribution card
    /// it ends on (#442).
    pub credits: RenderedCredits,
    /// The excerpts for commentary it shows (#479), with all that their
    /// measures and their record need; `None` for one that shows none.
    pub excerpts: Option<crate::ShownExcerpts>,
    /// The graphics its composed scenes were made in (#504): what the video
    /// keeps once this file is out. `None` with no composed scene.
    pub graphics: Option<crate::Graphics>,
    /// The job that rendered it; `None` for one rendered before it was
    /// recorded.
    pub job: Option<JobId>,
    /// What the gates of its review warned of when it was rendered.
    pub warnings: Vec<Gate>,
    /// The World's pictures its composed scenes showed (#825): what the
    /// video keeps once this file is out.
    pub shows: Vec<crate::ShownLink>,
    pub rendered_at: SystemTime,
}

/// What a rendered file shows that its posts credit (#442): the files of
/// the cut, and the attribution card it ends on, if any. A file rendered
/// before attribution has none: nothing found or declared could reach a
/// cut then.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RenderedCredits {
    /// The files it shows, each once, in the order they first appear.
    pub files: Vec<String>,
    /// The fingerprint of the attribution block its card shows
    /// (`crate::block_fingerprint`); `None` when it ends on no card.
    pub card: Option<String>,
    /// How long its card runs; zero without one.
    pub card_length: Duration,
}

impl Render {
    /// Whether the file's loudness landed within the tolerance of its
    /// preset's target. A silent render has nothing to land.
    pub fn loudness_on_target(&self) -> Option<bool> {
        self.loudness
            .filter(|loudness| !loudness.is_silent())
            .map(|loudness| loudness.is_on_target(self.preset.loudness.lufs()))
    }
}

/// Persistence port for renders.
pub trait RenderRepository: Send + Sync {
    /// The project's renders, in `Network::ALL` order.
    fn renders(&self, project: VideoProjectId) -> Result<Vec<Render>, RepositoryError>;

    /// Saves a render, replacing the project's earlier one for the same
    /// account, and any other target's for the same network: each network
    /// has one file. What it was cut from is kept (`RenderedCut`), and that of
    /// earlier files no render, post or export points to any more is let go.
    fn save_render(&self, render: &Render) -> Result<(), RepositoryError>;

    /// What the file `render` was cut from, while the project's render, a
    /// post or an export points to it.
    fn rendered_cut(&self, render: RenderId) -> Result<Option<RenderedCut>, RepositoryError>;

    /// The video's own render settings (#360), per network, over the
    /// account's or the network's preset; networks without any are left
    /// out. In `Network::ALL` order.
    fn render_settings(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<(Network, PresetOverrides)>, RepositoryError>;

    /// Keeps the video's own render settings for `network`; empty ones
    /// remove them.
    fn save_render_settings(
        &self,
        project: VideoProjectId,
        network: Network,
        settings: &PresetOverrides,
    ) -> Result<(), RepositoryError>;
}

impl<T: RenderRepository + ?Sized> RenderRepository for Arc<T> {
    fn renders(&self, project: VideoProjectId) -> Result<Vec<Render>, RepositoryError> {
        (**self).renders(project)
    }

    fn save_render(&self, render: &Render) -> Result<(), RepositoryError> {
        (**self).save_render(render)
    }

    fn rendered_cut(&self, render: RenderId) -> Result<Option<RenderedCut>, RepositoryError> {
        (**self).rendered_cut(render)
    }

    fn render_settings(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<(Network, PresetOverrides)>, RepositoryError> {
        (**self).render_settings(project)
    }

    fn save_render_settings(
        &self,
        project: VideoProjectId,
        network: Network,
        settings: &PresetOverrides,
    ) -> Result<(), RepositoryError> {
        (**self).save_render_settings(project, network, settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VideoFormat;

    fn cut() -> CutFacts {
        CutFacts {
            duration: Duration::from_secs(58),
            aspect: AspectRatio::Vertical,
            captions_shown: true,
            has_captions: true,
            lacks_music: false,
            missing_media: 0,
            mix: Some(MeasuredLoudness {
                integrated: -16.0,
                true_peak: -6.0,
            }),
        }
    }

    #[test]
    fn a_short_that_fits_every_preset_passes_clean() {
        let cut = cut();
        assert!(cut_gates(&cut).is_empty());
        for network in [Network::YouTube, Network::TikTok, Network::InstagramReels] {
            assert_eq!(
                output_gates(
                    &cut,
                    network,
                    &network.render_preset(VideoFormat::Short),
                    Some(true)
                ),
                vec![],
                "{network}"
            );
        }
    }

    #[test]
    fn a_cut_over_the_networks_limit_blocks_that_output_only() {
        let cut = CutFacts {
            duration: Duration::from_secs(150),
            ..cut()
        };
        let x = output_gates(
            &cut,
            Network::X,
            &Network::X.render_preset(VideoFormat::Short),
            Some(true),
        );
        assert_eq!(
            x,
            vec![Gate::TooLong {
                limit: MaxDuration::from_seconds(140).unwrap()
            }]
        );
        assert!(x[0].blocks());
        assert!(
            output_gates(
                &cut,
                Network::YouTube,
                &Network::YouTube.render_preset(VideoFormat::Short),
                Some(true)
            )
            .is_empty()
        );
    }

    #[test]
    fn a_long_youtube_video_past_15_minutes_warns_about_verification() {
        let long = |seconds| CutFacts {
            duration: Duration::from_secs(seconds),
            aspect: AspectRatio::Landscape,
            ..cut()
        };
        let preset = Network::YouTube.render_preset(VideoFormat::Long);
        assert!(output_gates(&long(15 * 60), Network::YouTube, &preset, Some(true)).is_empty());
        let gates = output_gates(&long(15 * 60 + 1), Network::YouTube, &preset, Some(true));
        assert_eq!(gates, vec![Gate::LongForUnverified]);
        assert!(!gates[0].blocks());
        let kick = Network::Kick.render_preset(VideoFormat::Long);
        assert!(output_gates(&long(20 * 60), Network::Kick, &kick, Some(true)).is_empty());
    }

    #[test]
    fn the_attribution_card_counts_in_the_length_limits() {
        let short = |seconds| CutFacts {
            duration: Duration::from_secs(seconds),
            ..cut()
        };
        let x = Network::X.render_preset(VideoFormat::Short);
        let card = Duration::from_secs(4);
        // 2 min 16 s fits X's 2 min 20 s; with a 4-second card it is over.
        assert!(
            output_gates_with_card(&short(136), Network::X, &x, Some(true), Duration::ZERO)
                .is_empty()
        );
        assert!(output_gates_with_card(&short(136), Network::X, &x, Some(true), card).is_empty());
        assert_eq!(
            output_gates_with_card(&short(137), Network::X, &x, Some(true), card),
            vec![Gate::TooLong {
                limit: x.max_duration
            }]
        );
        let long = CutFacts {
            duration: Duration::from_secs(15 * 60 - 2),
            aspect: AspectRatio::Landscape,
            ..cut()
        };
        let youtube = Network::YouTube.render_preset(VideoFormat::Long);
        assert_eq!(
            output_gates_with_card(&long, Network::YouTube, &youtube, Some(true), card),
            vec![Gate::LongForUnverified]
        );
    }

    #[test]
    fn exactly_the_limit_is_allowed() {
        let cut = CutFacts {
            duration: Duration::from_secs(180),
            ..cut()
        };
        assert!(
            output_gates(
                &cut,
                Network::YouTube,
                &Network::YouTube.render_preset(VideoFormat::Short),
                Some(true)
            )
            .is_empty()
        );
    }

    #[test]
    fn a_codec_no_encoder_handles_blocks_once_encoders_are_known() {
        let preset = Network::YouTube.render_preset(VideoFormat::Short);
        assert_eq!(
            output_gates(&cut(), Network::YouTube, &preset, Some(false)),
            vec![Gate::NoEncoder(VideoCodec::H264)]
        );
        assert!(output_gates(&cut(), Network::YouTube, &preset, None).is_empty());
    }

    #[test]
    fn another_frame_shape_is_a_warning() {
        let gates = output_gates(
            &cut(),
            Network::Kick,
            &Network::Kick.render_preset(VideoFormat::Short),
            Some(true),
        );
        assert_eq!(
            gates,
            vec![Gate::Reframed {
                cut: AspectRatio::Vertical,
                output: AspectRatio::Landscape
            }]
        );
        assert_eq!(gates[0].level(), GateLevel::Warning);
    }

    #[test]
    fn captions_off_and_missing_media_flag_the_cut() {
        let cut = CutFacts {
            captions_shown: false,
            missing_media: 2,
            ..cut()
        };
        assert_eq!(
            cut_gates(&cut),
            vec![Gate::CaptionsOff, Gate::MissingMedia(2)]
        );
        assert!(cut_gates(&cut).iter().all(|gate| !gate.blocks()));
    }

    #[test]
    fn no_music_under_the_narration_is_a_warning_about_the_cut() {
        let cut = CutFacts {
            lacks_music: true,
            ..cut()
        };
        assert_eq!(cut_gates(&cut), vec![Gate::NoMusic]);
        assert!(!Gate::NoMusic.blocks());
        assert!(Gate::NoMusic.of_the_cut());
        let kept = warnings_json(&[Gate::NoMusic]);
        assert_eq!(warnings_from_json(&kept), [Gate::NoMusic]);
    }

    #[test]
    fn a_quiet_mix_far_from_the_target_is_flagged_with_its_gain() {
        let cut = CutFacts {
            mix: Some(MeasuredLoudness {
                integrated: -24.5,
                true_peak: -14.0,
            }),
            ..cut()
        };
        let gates = output_gates(
            &cut,
            Network::YouTube,
            &Network::YouTube.render_preset(VideoFormat::Short),
            Some(true),
        );
        assert_eq!(gates, vec![Gate::LoudnessFar { gain: 10.5 }]);
    }

    #[test]
    fn a_gain_pushing_peaks_over_the_ceiling_says_they_get_limited() {
        let cut = CutFacts {
            mix: Some(MeasuredLoudness {
                integrated: -18.0,
                true_peak: -2.0,
            }),
            ..cut()
        };
        // +4 dB takes the peak from −2 to +2 dBTP.
        assert_eq!(
            output_gates(
                &cut,
                Network::YouTube,
                &Network::YouTube.render_preset(VideoFormat::Short),
                Some(true)
            ),
            vec![Gate::PeaksLimited]
        );
    }

    #[test]
    fn a_silent_mix_is_flagged_once_and_never_normalized() {
        let cut = CutFacts {
            mix: Some(MeasuredLoudness {
                integrated: f64::NEG_INFINITY,
                true_peak: f64::NEG_INFINITY,
            }),
            ..cut()
        };
        assert_eq!(cut_gates(&cut), vec![Gate::Silent]);
        assert!(
            output_gates(
                &cut,
                Network::YouTube,
                &Network::YouTube.render_preset(VideoFormat::Short),
                Some(true)
            )
            .is_empty()
        );
    }

    #[test]
    fn a_render_lands_on_target_within_the_tolerance() {
        let on = MeasuredLoudness {
            integrated: -14.8,
            true_peak: -1.2,
        };
        assert!(on.is_on_target(-14.0));
        let off = MeasuredLoudness {
            integrated: -15.2,
            ..on
        };
        assert!(!off.is_on_target(-14.0));
        let silent = MeasuredLoudness {
            integrated: -80.0,
            true_peak: -90.0,
        };
        assert!(silent.is_silent() && !silent.is_on_target(-14.0));
    }

    #[test]
    fn warnings_read_back_and_what_blocks_is_none() {
        let warnings = [
            Gate::LongForUnverified,
            Gate::Reframed {
                cut: AspectRatio::Landscape,
                output: AspectRatio::Vertical,
            },
            Gate::CaptionsOff,
            Gate::MissingMedia(2),
            Gate::Silent,
            Gate::LoudnessFar { gain: 6.5 },
            Gate::PeaksLimited,
            Gate::ValuesFlagged(3),
            Gate::StillStretches {
                count: 2,
                longest: Duration::from_millis(14_200),
                limit: Duration::from_secs(10),
            },
            Gate::MouthsApart(2),
            Gate::DepthLeftOut(4),
            Gate::QuickVersions(2),
        ];
        let mut gates = warnings.to_vec();
        gates.push(Gate::NoEncoder(VideoCodec::H264));
        assert_eq!(warnings_from_json(&warnings_json(&gates)), warnings);
        assert!(warnings_from_json("").is_empty());
        assert_eq!(
            warnings_from_json(r#"[{"gate":"tomorrow"},{"gate":"silent"}]"#),
            [Gate::Silent]
        );
    }
}
