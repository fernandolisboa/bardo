//! The excerpt record (docs/spec/dossier.md *The record*): one text file
//! that lists every excerpt a rendered file shows. The times are what the
//! render kept; what the user declares is read when the record is written.

use std::path::Path;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    BasisKind, CommentaryExcerpt, MediaRights, Network, Purpose, RenderId, RepositoryError,
    ShownClip, ShownExcerpts, ShownPercent, VideoProject, VideoProjectId, local_time,
    video_file_name,
};

use super::Bardo;
use crate::Text;
use crate::export::unix_millis;

/// A clip of an excerpt: when it shows in the video, what it takes of its
/// file, and whether it is heard.
type RecordClip = ((Duration, Duration), (Duration, Duration), bool);

/// Everything a record says of one excerpt.
#[derive(Debug, Clone)]
struct Entry {
    /// The excerpt or its file is no longer the video's.
    removed: bool,
    file_name: String,
    work: String,
    /// The declaration as it is now: basis, when, credit line, notice.
    declared: Option<(BasisKind, SystemTime, String, String)>,
    /// Start and end on the video and in the file, and whether it is heard.
    clips: Vec<RecordClip>,
    length: Duration,
    file_share: ShownPercent,
    /// Whether other excerpts of the same file count in that share.
    shared: bool,
    purpose: Option<Purpose>,
    ties: Vec<(Duration, String)>,
}

/// What a record says, whatever the language it is written in.
#[derive(Debug, Clone)]
struct Content {
    title: String,
    file: String,
    network: Network,
    length: Duration,
    count: usize,
    works: usize,
    time: Duration,
    share: ShownPercent,
    commentary: Duration,
    commentary_share: ShownPercent,
    entries: Vec<Entry>,
}

/// A record ready to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    pub(crate) text: String,
    /// What it says, without the day, Bardo's version or the language: an
    /// export is out of date when this changes.
    pub(crate) stamp: String,
}

/// A rendered file whose record *Save the record…* can write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptRecord {
    pub network: Network,
    /// It is the file posted; else the last one rendered.
    pub posted: bool,
    pub render: RenderId,
    /// How long the file runs.
    pub length: Duration,
}

/// Why a record could not be saved.
#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    /// The file is no longer the last rendered nor the one posted.
    #[error("nothing is kept of the excerpts of that file any more")]
    Gone,
    #[error("the record could not be written: {0}")]
    NotWritten(#[from] std::io::Error),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl RecordError {
    pub fn message(&self) -> Text {
        match self {
            RecordError::Gone => Text::ExcerptsRecordGone,
            RecordError::NotWritten(_) | RecordError::Repository(_) => Text::ExcerptsRecordNotSaved,
        }
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tenths(time: Duration) -> u128 {
    (time.as_millis() + 50) / 100
}

fn whole_seconds(time: Duration) -> u64 {
    (time + Duration::from_millis(500)).as_secs()
}

impl Content {
    #[allow(clippy::too_many_arguments)]
    fn of(
        project: &VideoProject,
        network: Network,
        file: &str,
        length: Duration,
        shown: &ShownExcerpts,
        excerpts: &[CommentaryExcerpt],
        rights: &MediaRights,
        narration: Option<bardo_domain::NarrationId>,
        assets: &[bardo_domain::MediaAsset],
    ) -> Content {
        let measures = shown.measures();
        let entries = shown
            .readings(excerpts, narration)
            .into_iter()
            .map(|reading| {
                let asset = reading.shown.asset;
                let kept = shown.file(asset);
                let declaration = rights
                    .declarations
                    .iter()
                    .find(|declaration| declaration.asset == asset);
                let there = assets.iter().any(|held| held.id == asset);
                let length = kept.map_or(Duration::MAX, |file| file.length);
                Entry {
                    removed: reading.now.is_none() || !there,
                    file_name: kept.map(|file| file.name.clone()).unwrap_or_default(),
                    work: declaration
                        .filter(|declaration| declaration.basis.is_commentary())
                        .map(|declaration| declaration.basis.detail())
                        .or(kept.map(|file| file.work.as_str()))
                        .map(one_line)
                        .unwrap_or_default(),
                    declared: declaration.map(|declaration| {
                        (
                            declaration.basis.kind(),
                            declaration.declared_at,
                            one_line(&declaration.credit_line),
                            one_line(&declaration.notice),
                        )
                    }),
                    clips: (ShownClip::joined(&reading.shown.clips).iter())
                        .map(|clip| {
                            (
                                (clip.at, clip.end()),
                                (clip.from, clip.until(length)),
                                clip.heard,
                            )
                        })
                        .collect(),
                    length: reading.shown.length(),
                    file_share: measures
                        .file(asset)
                        .map(|file| file.share)
                        .unwrap_or_default(),
                    shared: shown
                        .excerpts
                        .iter()
                        .filter(|one| one.asset == asset)
                        .count()
                        > 1,
                    purpose: reading.now.map(|now| now.purpose.clone()),
                    ties: (reading.held.iter())
                        .map(|tie| (tie.at, one_line(&tie.text)))
                        .collect(),
                }
            })
            .collect();
        Content {
            title: one_line(&project.title),
            file: file.to_owned(),
            network,
            length,
            count: measures.count,
            works: measures.works,
            time: measures.time,
            share: measures.share,
            commentary: measures.commentary,
            commentary_share: measures.commentary_share,
            entries,
        }
    }

    /// FNV-1a of what it says, the same on any machine and version.
    fn stamp(&self) -> String {
        let entries: Vec<_> = self
            .entries
            .iter()
            .map(|entry| {
                serde_json::json!({
                    "removed": entry.removed,
                    "file": entry.file_name,
                    "work": entry.work,
                    "declared": entry.declared.as_ref().map(|(basis, at, credit, notice)| {
                        serde_json::json!([basis.code(), unix_millis(*at), credit, notice])
                    }),
                    "clips": entry.clips.iter().map(|(video, file, heard)| {
                        serde_json::json!([
                            tenths(video.0) as u64,
                            tenths(video.1) as u64,
                            tenths(file.0) as u64,
                            tenths(file.1) as u64,
                            heard
                        ])
                    }).collect::<Vec<_>>(),
                    "share": entry.file_share.value(),
                    "purpose": entry.purpose.as_ref().map(|purpose| {
                        serde_json::json!([purpose.kind.map(|kind| kind.code()), purpose.words()])
                    }),
                    "ties": entry.ties.iter().map(|(at, text)| {
                        serde_json::json!([tenths(*at) as u64, text])
                    }).collect::<Vec<_>>(),
                })
            })
            .collect();
        let said = serde_json::json!({
            "title": self.title,
            "file": self.file,
            "length": self.length.as_secs(),
            "works": self.works,
            "share": self.share.value(),
            "commentary": whole_seconds(self.commentary),
            "commentary_share": self.commentary_share.value(),
            "excerpts": entries,
        });
        let hash = said
            .to_string()
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
        format!("{hash:016x}")
    }
}

impl Bardo {
    /// The record of the file `file` of `network`, `length` long, that shows
    /// `shown`.
    pub(crate) fn excerpts_record(
        &self,
        project: &VideoProject,
        network: Network,
        file: &str,
        length: Duration,
        shown: &ShownExcerpts,
    ) -> Result<Record, RepositoryError> {
        let content = Content::of(
            project,
            network,
            file,
            length,
            shown,
            &self.commentary_excerpts.commentary_excerpts(project.id)?,
            &self.media_rights.media_rights(project.id)?,
            self.narrations
                .narration(project.id)?
                .map(|narration| narration.id),
            &self.media_assets.media_assets(project.id)?,
        );
        Ok(Record {
            stamp: content.stamp(),
            text: self.record_text(&content, bardo_domain::now()),
        })
    }

    fn record_text(&self, content: &Content, now: SystemTime) -> String {
        let day = |at: SystemTime| {
            let local = local_time(at, &self.zone);
            format!("{}-{:02}-{:02}", local.year, local.month, local.day)
        };
        let clock = |time: Duration| self.clock(whole_seconds(time));
        let mut lines = vec![
            self.text(Text::ExcerptsRecordTitle).into_owned(),
            self.text_with(Text::ExcerptsRecordVideo, &[("title", &content.title)]),
            self.text_with(
                Text::ExcerptsRecordFile,
                &[
                    ("file", &content.file),
                    ("network", &self.text(Text::NetworkName(content.network))),
                    ("length", &self.clock(content.length.as_secs())),
                ],
            ),
            self.text_with(
                Text::ExcerptsRecordWritten,
                &[("version", env!("CARGO_PKG_VERSION")), ("day", &day(now))],
            ),
            String::new(),
            self.text_with(
                Text::ExcerptsRecordCount,
                &[
                    ("n", &content.count.to_string()),
                    (
                        "works",
                        &self.counted(
                            content.works,
                            Text::ExcerptsWorksOne,
                            Text::ExcerptsWorksMany,
                        ),
                    ),
                    ("time", &clock(content.time)),
                    ("share", &self.shown_percent(content.share)),
                ],
            ),
            self.text_with(
                Text::ExcerptsRecordCommentary,
                &[
                    ("time", &clock(content.commentary)),
                    ("share", &self.shown_percent(content.commentary_share)),
                ],
            ),
        ];
        for (index, entry) in content.entries.iter().enumerate() {
            lines.push(String::new());
            self.record_entry(index + 1, entry, &day, &mut lines);
        }
        lines.push(String::new());
        lines.push(self.text(Text::ExcerptsRecordDeclared).into_owned());
        let mut text = lines.join("\r\n");
        text.push_str("\r\n");
        text
    }

    fn record_entry(
        &self,
        number: usize,
        entry: &Entry,
        day: &dyn Fn(SystemTime) -> String,
        lines: &mut Vec<String>,
    ) {
        let missing = |text: Text| self.text(text).into_owned();
        let work = match entry.work.is_empty() {
            true => entry.file_name.clone(),
            false => entry.work.clone(),
        };
        lines.push(format!("{number}. {work}"));
        let mut say = |line: String| lines.push(format!("   {line}"));
        if entry.removed {
            say(self.text_with(
                Text::ExcerptsRecordRemoved,
                &[("file", &one_line(&entry.file_name))],
            ));
        }
        if let Some((basis, at, credit, notice)) = &entry.declared {
            if !credit.is_empty() {
                say(self.text_with(Text::ExcerptsRecordCredit, &[("credit", credit)]));
            }
            if !notice.is_empty() {
                say(self.text_with(Text::ExcerptsRecordNotice, &[("notice", notice)]));
            }
            let local = local_time(*at, &self.zone);
            say(self.text_with(
                Text::ExcerptsRecordBasis,
                &[
                    ("basis", &self.text(Text::DeclaredBasisName(*basis))),
                    ("day", &day(*at)),
                    ("time", &format!("{:02}:{:02}", local.hour, local.minute)),
                ],
            ));
        }
        let span = |(from, to): (Duration, Duration)| {
            self.text_with(
                Text::ExcerptsRecordSpan,
                &[
                    ("from", &self.clock_tenths(from)),
                    ("to", &self.clock_tenths(to)),
                ],
            )
        };
        let spans = |of: &dyn Fn(&RecordClip) -> (Duration, Duration)| {
            entry
                .clips
                .iter()
                .map(|clip| span(of(clip)))
                .collect::<Vec<_>>()
                .join("; ")
        };
        say(self.text_with(
            Text::ExcerptsRecordInVideo,
            &[("spans", &spans(&|clip| clip.0))],
        ));
        say(self.text_with(
            if entry.shared {
                Text::ExcerptsRecordInFileShared
            } else {
                Text::ExcerptsRecordInFile
            },
            &[
                ("spans", &spans(&|clip| clip.1)),
                ("length", &self.clock(whole_seconds(entry.length))),
                ("share", &self.shown_percent(entry.file_share)),
            ],
        ));
        let heard = entry.clips.iter().any(|clip| clip.2);
        say(missing(if heard {
            Text::ExcerptsRecordHeard
        } else {
            Text::ExcerptsRecordNotHeard
        }));
        // What was said of one removed since is not known any more.
        if let Some(purpose) = &entry.purpose {
            let said = purpose
                .is_said()
                .then(|| self.purpose_text(purpose))
                .flatten()
                .unwrap_or_else(|| missing(Text::ExcerptNotSaid));
            say(self.text_with(Text::ExcerptsRecordPurpose, &[("purpose", &said)]));
        }
        if entry.ties.is_empty() {
            say(missing(Text::ExcerptsRecordCommentedNone));
        } else {
            say(missing(Text::ExcerptsRecordCommented));
            for (at, text) in &entry.ties {
                say(format!(
                    "- {} {}",
                    self.clock_tenths(*at),
                    self.text_with(Text::ExcerptQuoted, &[("words", text)])
                ));
            }
        }
    }

    /// A time to the tenth of a second: `1:02.0`, `1:18:20,4`.
    fn clock_tenths(&self, time: Duration) -> String {
        let tenths = tenths(time);
        format!(
            "{}{}{}",
            self.clock(u64::try_from(tenths / 10).unwrap_or(u64::MAX)),
            self.text(Text::DecimalSeparator),
            tenths % 10
        )
    }

    /// The rendered files of `project` whose record can be saved, by
    /// network: the last one rendered and, where it is another, the one
    /// posted.
    pub fn kept_records(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<KeptRecord>, RepositoryError> {
        let renders = self.renders.renders(project)?;
        let mut kept: Vec<KeptRecord> = Vec::new();
        for publication in self.publications.publications(project)? {
            if let Some(cut) = self.renders.rendered_cut(publication.render)?
                && cut.excerpts.is_some()
            {
                kept.push(KeptRecord {
                    network: publication.network(),
                    posted: true,
                    render: cut.render,
                    length: cut.length,
                });
            }
        }
        for render in renders.iter().filter(|render| render.excerpts.is_some()) {
            if kept.iter().all(|one| one.render != render.id) {
                kept.push(KeptRecord {
                    network: render.network,
                    posted: false,
                    render: render.id,
                    length: render.duration,
                });
            }
        }
        let place = |network| Network::ALL.iter().position(|one| *one == network);
        kept.sort_by_key(|one| (place(one.network), !one.posted));
        Ok(kept)
    }

    /// The name *Save the record…* starts with.
    pub fn record_file_name(&self, project: VideoProjectId, record: &KeptRecord) -> String {
        let title = self
            .themes
            .project(project)
            .ok()
            .flatten()
            .map(|project| project.title)
            .unwrap_or_default();
        let video = video_file_name(&title);
        let stem = video.strip_suffix(".mp4").unwrap_or(&video);
        format!("{stem}-{}-excerpts.txt", record.network.code())
    }

    /// Writes the record of `record`'s file to `path`.
    pub fn save_record(
        &self,
        project: VideoProjectId,
        record: &KeptRecord,
        path: &Path,
    ) -> Result<(), RecordError> {
        let project = self
            .themes
            .project(project)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(RecordError::Gone)?;
        let cut = self
            .renders
            .rendered_cut(record.render)?
            .ok_or(RecordError::Gone)?;
        let shown = cut.excerpts.ok_or(RecordError::Gone)?;
        let post = self
            .posts_as_shown(project.id)?
            .into_iter()
            .find(|post| post.network == record.network)
            .map(|post| post.draft().title)
            .filter(|title| {
                !title.trim().is_empty() && record.network.metadata_rules().title.is_some()
            });
        let file = video_file_name(post.as_deref().unwrap_or(&project.title));
        let written = self.excerpts_record(&project, record.network, &file, cut.length, &shown)?;
        std::fs::write(path, written.text)?;
        Ok(())
    }
}
