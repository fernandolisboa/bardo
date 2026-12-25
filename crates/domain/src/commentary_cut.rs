//! Commentary excerpts on the cut (#479, docs/spec/dossier.md *Excerpts for
//! commentary*, *On the cut*). Every clip of a file on the basis of
//! commentary names the excerpt it plays.
//!
//! - **Over the voice** an excerpt covers the pictures, as a performed clip
//!   does, and nothing else moves.
//! - **In a pause** the picture and the voice are cut at the same frame, and
//!   everything from there on, on every track, moves later by its length.
//! - **With no voice under it**, whatever changes the length of its clip or
//!   takes it away moves everything after it, on every track, by the same
//!   amount: the pause stays as long as the excerpt is. This is read from
//!   the cut each time, not remembered.
//!
//! *Under* and *at its end or later* are compared in whole frames, since
//! words fall between them. Each of these is one [`Edit::SetTracks`], whose
//! undo puts back every track as it was.

use std::time::Duration;

use crate::{
    AudioItem, CommentaryExcerptId, Edge, Edit, EditError, ExcerptSound, Framing, ItemRef, Picture,
    Placing, ScenePlan, SourceRange, Timeline, Track, VideoItem, VideoSource, frame_time,
    min_length, nearest_frame, scene_at_narration,
};

/// Every item of the four tracks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllTracks {
    video: Vec<VideoItem>,
    narration: Vec<AudioItem>,
    music: Vec<AudioItem>,
    sfx: Vec<AudioItem>,
}

/// An excerpt as it goes on the cut: what it plays of its file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptFootage {
    pub id: CommentaryExcerptId,
    /// Its file in the project folder, and how long that is.
    pub file: String,
    pub length: Duration,
    pub stretches: Vec<SourceRange>,
    pub sound: ExcerptSound,
}

impl ExcerptFootage {
    /// Its clips, in whole frames, less what is past the file's end.
    fn clips(&self) -> Result<Vec<VideoItem>, EditError> {
        let last = nearest_frame(self.length);
        let clips: Vec<VideoItem> = self
            .stretches
            .iter()
            .filter_map(|stretch| {
                let start = nearest_frame(stretch.start);
                let frames = nearest_frame(stretch.end).min(last).checked_sub(start)?;
                (frames > 0).then(|| VideoItem {
                    picture: Picture::Footage(self.file.clone()),
                    source: VideoSource::Clip {
                        file: self.file.clone(),
                        length: self.length,
                        stretched_from: None,
                        from: Duration::ZERO,
                    },
                    start: frame_time(start),
                    at: Duration::ZERO,
                    duration: frame_time(frames),
                    framing: Framing::default(),
                    transition: None,
                    motion: None,
                    kept_as_is: false,
                    excerpt: Some(self.id),
                    sound: self.sound,
                })
            })
            .collect();
        if clips.is_empty() {
            return Err(EditError::TooShort);
        }
        Ok(clips)
    }
}

fn length_of(clips: &[VideoItem]) -> Duration {
    clips.iter().map(|clip| clip.duration).sum()
}

impl AllTracks {
    fn audio(&mut self) -> [&mut Vec<AudioItem>; 3] {
        [&mut self.narration, &mut self.music, &mut self.sfx]
    }

    /// Takes the time from `from` to `to` out of the audio tracks: what
    /// starts after it moves earlier, what starts in it goes to where it
    /// began, and what would then run into the next item ends there.
    fn close(&mut self, from: Duration, to: Duration) {
        let taken = to.saturating_sub(from);
        for items in self.audio() {
            for item in items.iter_mut() {
                if nearest_frame(item.at) >= nearest_frame(to) {
                    item.at = item.at.saturating_sub(taken);
                } else if nearest_frame(item.at) >= nearest_frame(from) {
                    item.at = from;
                }
            }
            for index in 1..items.len() {
                let next = items[index].at;
                let item = &mut items[index - 1];
                item.duration = item.duration.min(next.saturating_sub(item.at));
            }
            items.retain(|item| item.duration >= min_length());
        }
    }

    /// Makes room for `by` in the audio tracks: what starts at frame `from`
    /// or later moves later.
    fn open(&mut self, from: u64, by: Duration) {
        for items in self.audio() {
            for item in items.iter_mut() {
                if nearest_frame(item.at) >= from {
                    item.at += by;
                }
            }
        }
    }

    /// Cuts the voice at frame `at`: the item playing across it becomes two.
    fn cut_voice(&mut self, at: u64) {
        let Some(index) = self
            .narration
            .iter()
            .position(|item| nearest_frame(item.at) < at && at < nearest_frame(item.end()))
        else {
            return;
        };
        let time = frame_time(at);
        let item = &mut self.narration[index];
        let mut second = item.clone();
        let first = time - item.at;
        second.start += first;
        second.at = time;
        second.duration = item.end() - time;
        second.fade_in = Duration::ZERO;
        item.duration = first;
        item.fade_out = Duration::ZERO;
        self.narration.insert(index + 1, second);
        // Less than a frame of voice is nothing to play.
        self.narration.retain(|item| item.duration >= min_length());
    }
}

impl Timeline {
    /// This timeline knowing which files are on the basis of commentary.
    pub fn with_commentary(mut self, files: Vec<String>) -> Timeline {
        self.commentary = files;
        self
    }

    /// The files on the basis of commentary.
    pub fn commentary(&self) -> &[String] {
        &self.commentary
    }

    /// The excerpt video item `index` plays, while its file is on the basis
    /// of commentary.
    pub fn excerpt_at(&self, index: usize) -> Option<CommentaryExcerptId> {
        self.excerpt_of(self.video.get(index)?)
    }

    pub(crate) fn excerpt_of(&self, item: &VideoItem) -> Option<CommentaryExcerptId> {
        let file = item.source.file()?;
        item.excerpt
            .filter(|_| self.commentary.iter().any(|known| known == file))
    }

    /// The excerpts the cut plays, each once, in the order they first show.
    pub fn excerpts(&self) -> Vec<CommentaryExcerptId> {
        let mut excerpts = Vec::new();
        for id in self.video.iter().filter_map(|item| self.excerpt_of(item)) {
            if !excerpts.contains(&id) {
                excerpts.push(id);
            }
        }
        excerpts
    }

    /// Whether the voice plays under any of the cut from `from` to `to`.
    fn voiced(&self, from: Duration, to: Duration) -> bool {
        let (from, to) = (nearest_frame(from), nearest_frame(to));
        self.narration
            .iter()
            .any(|item| nearest_frame(item.at) < to && from < nearest_frame(item.end()))
    }

    /// Whether the voice plays under any of video item `index`.
    pub fn is_voiced(&self, index: usize) -> bool {
        self.video
            .get(index)
            .is_some_and(|item| self.voiced(item.at, item.end()))
    }

    fn tracks(&self) -> AllTracks {
        AllTracks {
            video: self.video.clone(),
            narration: self.narration.clone(),
            music: self.music.clone(),
            sfx: self.sfx.clone(),
        }
    }

    /// Puts `tracks` in place, and gives the edit that puts back the ones
    /// there were.
    pub(crate) fn set_tracks(&mut self, tracks: AllTracks) -> Edit {
        let before = self.tracks();
        (self.video, self.narration) = (tracks.video, tracks.narration);
        (self.music, self.sfx) = (tracks.music, tracks.sfx);
        Edit::SetTracks(Box::new(before))
    }

    /// Whether `tracks` can go on this cut: a highlight's voice is read off
    /// its picture, so its tracks do not go in this way.
    pub(crate) fn can_take_tracks(&self, tracks: &AllTracks) -> Result<(), EditError> {
        if self.is_tied() {
            return Err(EditError::WrongTrack);
        }
        tracks.video.iter().try_for_each(|item| self.takes(item))
    }

    /// The tracks after `edit`, when it changes the length of a clip that
    /// plays an excerpt or takes it off; `None` for any other edit. Its undo
    /// is always the tracks as they were: whether the voice plays under the
    /// clip may not read the same once it is made.
    pub(crate) fn with_an_excerpt_changed(
        &self,
        edit: &Edit,
    ) -> Result<Option<AllTracks>, EditError> {
        let (Edit::Trim { track, index, .. } | Edit::Delete { track, index }) = *edit else {
            return Ok(None);
        };
        // A highlight's voice follows its picture: its edits are its own.
        if track != Track::Video || self.is_tied() || self.excerpt_at(index).is_none() {
            return Ok(None);
        }
        let clip = &self.video[index];
        let (start, end) = (clip.at, clip.end());
        let alone = !self.is_voiced(index);
        let mut after = self.clone();
        if let Edit::Trim { edge, by, .. } = *edit {
            after.trim(Track::Video, index, edge, by)?;
            let mut tracks = after.tracks();
            let (was, now) = (clip.duration, after.video[index].duration);
            if alone {
                match edge {
                    Edge::End if now < was => tracks.close(start + now, end),
                    Edge::End => tracks.open(nearest_frame(end), now - was),
                    Edge::Start if now < was => tracks.close(start, start + (was - now)),
                    // What starts with the clip goes on starting with it.
                    Edge::Start => tracks.open(nearest_frame(start) + 1, now - was),
                }
            }
            return Ok(Some(tracks));
        }
        after.delete(Track::Video, index)?;
        let mut tracks = after.tracks();
        if alone {
            tracks.close(start, end);
        }
        Ok(Some(tracks))
    }

    /// The edit that puts an excerpt on the cut at `at`, and its first clip.
    /// In a pause it goes at the nearest end of a sentence (`ends`, times in
    /// the narration file) or the start of the cut, after the excerpts in a
    /// pause already there when those are nearer that way.
    pub fn place_excerpt(
        &self,
        footage: &ExcerptFootage,
        placing: Placing,
        at: Duration,
        ends: &[Duration],
    ) -> Result<(Edit, ItemRef), EditError> {
        let spot = match placing {
            Placing::OverVoice => nearest_frame(at),
            Placing::InPause => self.nearest_pause(at, ends),
        };
        let (after, placed) = self.with_excerpt(footage.clips()?, placing, spot)?;
        Ok((Edit::SetTracks(Box::new(after.tracks())), placed))
    }

    /// The frame where the voice can stop that is nearest `at`.
    fn nearest_pause(&self, at: Duration, ends: &[Duration]) -> u64 {
        let mut spots = vec![0];
        spots.extend(
            ends.iter()
                .filter_map(|end| self.on_narration(*end))
                .map(nearest_frame),
        );
        for spot in spots.clone() {
            let mut after = spot;
            while let Some(end) = self.pause_from(after) {
                after = end;
                spots.push(after);
            }
        }
        let at = nearest_frame(at);
        spots
            .into_iter()
            .min_by_key(|spot| (spot.abs_diff(at), *spot))
            .unwrap_or(0)
    }

    /// Where the excerpt in a pause that starts at frame `from` ends.
    fn pause_from(&self, from: u64) -> Option<u64> {
        let index = self
            .video
            .iter()
            .position(|item| nearest_frame(item.at) == from)?;
        (self.excerpt_at(index).is_some() && !self.is_voiced(index))
            .then(|| nearest_frame(self.video[index].end()))
    }

    /// This cut with `clips` on it from frame `spot`, and the first of them.
    fn with_excerpt(
        &self,
        clips: Vec<VideoItem>,
        placing: Placing,
        spot: u64,
    ) -> Result<(Timeline, ItemRef), EditError> {
        let mut after = self.clone();
        let placed = match placing {
            Placing::OverVoice => {
                let to = spot + nearest_frame(length_of(&clips));
                let (edit, placed) = self.overwrite_with(spot, to, clips)?;
                after.apply(&edit)?;
                placed
            }
            Placing::InPause => {
                let mut tracks = self.tracks();
                tracks.cut_voice(spot);
                tracks.open(spot, length_of(&clips));
                let index = open_picture(&mut tracks.video, spot);
                tracks.video.splice(index..index, clips);
                self.can_take_tracks(&tracks)?;
                after.set_tracks(tracks);
                after.relayout();
                ItemRef::video(index)
            }
        };
        Ok((after, placed))
    }

    /// The edit that puts excerpts back on the cut, each where the cut plays
    /// a moment of the narration file (the start of its first tied
    /// sentence), the way it was last placed, and the first clip of the
    /// first of them. One goes after another already there. In a pause it
    /// goes right there, with no search for the end of a sentence.
    pub fn put_excerpts_back(
        &self,
        excerpts: &[(ExcerptFootage, Placing, Duration)],
    ) -> Result<(Edit, ItemRef), EditError> {
        let mut after = self.clone();
        for (footage, placing, moment) in excerpts {
            let mut spot = nearest_frame(after.heard_at(*moment).ok_or(EditError::NotHeard)?);
            while let Some(end) = match placing {
                Placing::OverVoice => after.excerpt_over(spot),
                Placing::InPause => after.pause_from(spot),
            } {
                spot = end;
            }
            after = after.with_excerpt(footage.clips()?, *placing, spot)?.0;
        }
        let first = excerpts.first().ok_or(EditError::NoChange)?.0.id;
        let placed = after
            .video
            .iter()
            .position(|item| item.excerpt == Some(first))
            .ok_or(EditError::NoSuchItem)?;
        Ok((
            Edit::SetTracks(Box::new(after.tracks())),
            ItemRef::video(placed),
        ))
    }

    /// Where the excerpt that shows at frame `at` ends.
    fn excerpt_over(&self, at: u64) -> Option<u64> {
        let index = self
            .video
            .iter()
            .position(|item| nearest_frame(item.at) <= at && at < nearest_frame(item.end()))?;
        self.excerpt_at(index)?;
        Some(nearest_frame(self.video[index].end()))
    }

    /// The edit that takes every clip of excerpt `id` off the cut. Clips
    /// that touch go together, the last first: with no voice under them the
    /// gap closes on every track; over the voice their time goes to the
    /// picture before them, or after them, unless it is an excerpt or a
    /// performed clip, or else to the scenes of `plan` the voice speaks.
    pub fn take_off(&self, id: CommentaryExcerptId, plan: &ScenePlan) -> Result<Edit, EditError> {
        let mut after = self.clone();
        let mut found = false;
        while let Some(last) = after
            .video
            .iter()
            .rposition(|item| after.excerpt_of(item) == Some(id))
        {
            found = true;
            let first = (0..last)
                .rev()
                .take_while(|&index| after.excerpt_at(index) == Some(id))
                .last()
                .unwrap_or(last);
            after = after.without(first, last, plan)?;
        }
        if !found {
            return Err(EditError::NoSuchItem);
        }
        Ok(Edit::SetTracks(Box::new(after.tracks())))
    }

    /// This cut without its video items `first` to `last`, clips of one
    /// excerpt.
    fn without(&self, first: usize, last: usize, plan: &ScenePlan) -> Result<Timeline, EditError> {
        let (from, to) = (self.video[first].at, self.video[last].end());
        let time = to - from;
        let mut tracks = self.tracks();
        tracks.video.drain(first..=last);
        let takes_time = |index: Option<usize>| {
            index.filter(|&index| {
                index < self.video.len()
                    && self.excerpt_at(index).is_none()
                    && self.performed_at(index).is_none()
            })
        };
        if !self.voiced(from, to) {
            tracks.close(from, to);
        } else if let Some(before) = takes_time(first.checked_sub(1)) {
            tracks.video[before].duration += time;
        } else if takes_time(Some(last + 1)).is_some() {
            let item = &mut tracks.video[first];
            if item.has_source_time() {
                item.start = item.start.saturating_sub(time);
            }
            item.duration += time;
        } else {
            let scenes = self.scenes_spoken(from, to, plan);
            if scenes.is_empty() {
                return Err(EditError::NoSuchItem);
            }
            tracks.video.splice(first..first, scenes);
        }
        let mut after = self.clone();
        after.set_tracks(tracks);
        after.relayout();
        Ok(after)
    }

    /// The scenes of `plan` the voice speaks from `from` to `to`, as a rough
    /// cut shows them. A silence goes on with the scene before it.
    fn scenes_spoken(&self, from: Duration, to: Duration, plan: &ScenePlan) -> Vec<VideoItem> {
        let (first, last) = (nearest_frame(from), nearest_frame(to));
        let spoken = |frame: u64| {
            let time = frame_time(frame);
            let item = self.narration.iter().find(|item| {
                nearest_frame(item.at) <= frame && frame < nearest_frame(item.end())
            })?;
            let said = item.start + time.saturating_sub(item.at);
            Some((scene_at_narration(plan, said)?, said))
        };
        let Some(mut now) = (first..last).find_map(spoken) else {
            return Vec::new();
        };
        let mut runs: Vec<(usize, Duration, u64)> = Vec::new();
        for frame in first..last {
            now = spoken(frame).unwrap_or(now);
            match runs.last_mut() {
                Some((scene, _, frames)) if *scene == now.0 => *frames += 1,
                _ => runs.push((now.0, now.1, 1)),
            }
        }
        let mut at = first;
        runs.into_iter()
            .filter_map(|(scene, said, frames)| {
                let duration = frame_time(at + frames) - frame_time(at);
                at += frames;
                let mut item = VideoItem::of_scene(plan, scene, duration)?;
                if item.has_source_time() {
                    item.start = said.saturating_sub(plan.scenes()[scene].start);
                }
                Some(item)
            })
            .collect()
    }

    /// What the cut plays of excerpt `id`, in order; clips that play on from
    /// each other are one stretch.
    pub fn excerpt_stretches(&self, id: CommentaryExcerptId) -> Vec<SourceRange> {
        stretches_of(
            self.video
                .iter()
                .filter(|item| item.excerpt == Some(id))
                .map(|item| (item.start, item.duration)),
        )
    }

    /// Names an excerpt for each clip of `file` that plays none, asking
    /// `new` for each with what the clip plays and how it lies on the cut.
    /// Whether any was. The cut goes on sounding as it did: they play none of
    /// their sound.
    pub fn name_excerpts(
        &mut self,
        file: &str,
        mut new: impl FnMut(SourceRange, Placing) -> CommentaryExcerptId,
    ) -> bool {
        let mut named = false;
        for index in 0..self.video.len() {
            let item = &self.video[index];
            if item.excerpt.is_some() || item.source.file() != Some(file) {
                continue;
            }
            let stretch = SourceRange {
                start: item.start,
                end: item.start + item.duration,
            };
            let placing = if self.is_voiced(index) {
                Placing::OverVoice
            } else {
                Placing::InPause
            };
            let excerpt = new(stretch, placing);
            let item = &mut self.video[index];
            (item.excerpt, item.sound) = (Some(excerpt), ExcerptSound::default());
            named = true;
        }
        named
    }
}

/// The stretches of clips that start and last so, in order: one that plays
/// on from the one before it makes it longer.
pub(crate) fn stretches_of(clips: impl Iterator<Item = (Duration, Duration)>) -> Vec<SourceRange> {
    let mut stretches: Vec<SourceRange> = Vec::new();
    for (start, duration) in clips {
        let end = start + duration;
        match stretches.last_mut() {
            Some(last) if nearest_frame(last.end) == nearest_frame(start) => last.end = end,
            _ => stretches.push(SourceRange { start, end }),
        }
    }
    stretches
}

/// Cuts the picture at frame `at` and gives where what goes there is put. A
/// part shorter than a frame is left on the other side. A picture that ends
/// before plays on to it.
fn open_picture(video: &mut Vec<VideoItem>, at: u64) -> usize {
    let time = frame_time(at);
    let Some(index) = video.iter().position(|item| at < nearest_frame(item.end())) else {
        if let Some(last) = video.last_mut()
            && nearest_frame(last.end()) < at
        {
            last.duration = time - last.at;
        }
        return video.len();
    };
    let item = &mut video[index];
    if at <= nearest_frame(item.at) || time < item.at + min_length() {
        return index;
    }
    if time + min_length() > item.end() {
        return index + 1;
    }
    let first = time - item.at;
    let mut second = item.clone();
    second.transition = None;
    second.start += first;
    second.duration = item.duration - first;
    item.duration = first;
    video.insert(index + 1, second);
    index + 1
}
