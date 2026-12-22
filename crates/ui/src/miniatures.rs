//! Miniatures for a screen that lists videos (#400): the screen says
//! which pictures it lists, a background task finds or makes each one's
//! miniature, and the screen draws again as each arrives. Nothing here
//! reads the disk on the interface thread; until a miniature is there
//! its slot shows the placeholder.

use std::path::{Path, PathBuf};
use std::time::Duration;

use bardo_app::bardo_domain::{AspectRatio, ProjectColor, VideoFormat};
use bardo_app::{Bardo, MiniatureBook, MiniatureSlot};
use gpui_kit::prelude::*;
use gpui_kit::{App, Entity, Task};

use crate::parts::Miniature;

/// A screen's miniatures: the ones it has, and the tasks making the rest.
#[derive(Default)]
pub struct MiniatureLoader {
    book: MiniatureBook,
    /// The open project's color as it was when the screen last listed
    /// its videos: a placeholder's swatch.
    swatch: Option<ProjectColor>,
    /// One task per batch asked for; dropped (and so stopped) with the
    /// loader.
    making: Vec<Task<()>>,
}

impl MiniatureLoader {
    /// Notes that the screen lists `pictures` now and has the ones not on
    /// their way yet made in the background, in order; `loader` finds
    /// this loader in the screen again when one arrives.
    pub fn want<V: 'static>(
        &mut self,
        pictures: impl IntoIterator<Item = PathBuf>,
        bardo: &Entity<Bardo>,
        loader: fn(&mut V) -> &mut MiniatureLoader,
        cx: &mut Context<V>,
    ) {
        self.make(
            pictures.into_iter().map(|picture| (picture, None)),
            bardo,
            loader,
            cx,
        );
    }

    /// As [`Self::want`], for video files (#705): each one's miniature is
    /// its frame at the given moment.
    pub fn want_frames<V: 'static>(
        &mut self,
        videos: impl IntoIterator<Item = (PathBuf, Duration)>,
        bardo: &Entity<Bardo>,
        loader: fn(&mut V) -> &mut MiniatureLoader,
        cx: &mut Context<V>,
    ) {
        self.make(
            videos.into_iter().map(|(video, at)| (video, Some(at))),
            bardo,
            loader,
            cx,
        );
    }

    fn make<V: 'static>(
        &mut self,
        listed: impl Iterator<Item = (PathBuf, Option<Duration>)>,
        bardo: &Entity<Bardo>,
        loader: fn(&mut V) -> &mut MiniatureLoader,
        cx: &mut Context<V>,
    ) {
        self.swatch = swatch(bardo.read(cx));
        let wanted = self.book.want(listed);
        if wanted.is_empty() {
            return;
        }
        let worker = bardo.read(cx).miniature_worker();
        self.making.retain(|task| !task.is_ready());
        self.making.push(cx.spawn(async move |this, cx| {
            for picture in wanted {
                let made = cx
                    .background_executor()
                    .spawn({
                        let worker = worker.clone();
                        let picture = picture.clone();
                        async move {
                            match &picture {
                                (video, Some(at)) => worker.video_miniature(video, *at),
                                (picture, None) => worker.miniature(picture),
                            }
                        }
                    })
                    .await;
                let listed = this.update(cx, |this, cx| {
                    loader(this).book.made(&picture, made);
                    cx.notify();
                });
                // The screen is gone: nothing left to make them for.
                if listed.is_err() {
                    return;
                }
            }
        }));
    }

    /// The miniature of `picture` once it is made.
    pub fn ready(&self, picture: Option<&Path>) -> Option<PathBuf> {
        self.pictured(picture?.to_path_buf(), None)
    }

    /// The miniature of the moment `at` of `video` once it is made.
    pub fn ready_at(&self, video: Option<&Path>, at: Duration) -> Option<PathBuf> {
        self.pictured(video?.to_path_buf(), Some(at))
    }

    fn pictured(&self, file: PathBuf, at: Option<Duration>) -> Option<PathBuf> {
        match self.book.slot(Some(&(file, at))) {
            MiniatureSlot::Ready(miniature) => Some(miniature.to_path_buf()),
            MiniatureSlot::Placeholder => None,
        }
    }

    /// What the slot of a video with `picture` shows: its miniature once
    /// made, else the placeholder in the video's shape with the open
    /// project's color.
    pub fn miniature(&self, picture: Option<&Path>, format: VideoFormat) -> Miniature {
        Miniature {
            picture: self.ready(picture),
            upright: format.aspect() == AspectRatio::Vertical,
            swatch: self.swatch,
            initial: None,
        }
    }
}

/// The open project's color, for the swatch of a placeholder; `None`
/// with no project open (a video outside any project has no swatch).
fn swatch(bardo: &Bardo) -> Option<ProjectColor> {
    bardo.open_project_color()
}

/// Sweeps the cache of miniatures once, in the background: what nothing
/// asked for in a month goes.
pub fn sweep(bardo: &Entity<Bardo>, cx: &mut App) {
    let worker = bardo.read(cx).miniature_worker();
    cx.background_executor()
        .spawn(async move { worker.sweep() })
        .detach();
}
