//! A provider of dubs the tests answer for.

use std::sync::Mutex;
use std::time::Duration;

use bardo_domain::{
    ApiKey, ContentLanguage, DubHandle, DubRequest, DubStanding, DubbedLine, Dubber, MadeDub,
    ProviderFailure,
};

use crate::captures::testing::echo;
use crate::editor::testing::sound_of;

/// An order it took.
#[derive(Debug, Clone)]
pub(crate) struct Taken {
    pub(crate) audio: Vec<u8>,
    pub(crate) file_name: String,
    pub(crate) language: ContentLanguage,
    pub(crate) reference: String,
    /// Removed from the provider.
    pub(crate) forgotten: bool,
}

/// Dubs what it is sent into itself, louder and upside down, and says one
/// line over all of it. Each order is project 1, 2 and so on.
#[derive(Default)]
pub(crate) struct FakeDubber {
    pub(crate) taken: Mutex<Vec<Taken>>,
    /// Refuses the next orders, taking none.
    pub(crate) refuses: Mutex<Option<ProviderFailure>>,
    /// Takes the next order and fails to say so, once.
    pub(crate) loses: Mutex<Option<ProviderFailure>>,
    /// Finds nothing by its reference while set.
    pub(crate) hides: Mutex<bool>,
    /// What the next looks see, one each; then it is done.
    pub(crate) standings: Mutex<Vec<Result<DubStanding, ProviderFailure>>>,
    /// How many times a dub was made again.
    pub(crate) agains: Mutex<usize>,
}

impl FakeDubber {
    pub(crate) fn orders(&self) -> Vec<Taken> {
        self.taken.lock().unwrap().clone()
    }

    fn of(&self, dub: &DubHandle) -> usize {
        dub.project.parse::<usize>().unwrap() - 1
    }
}

fn handle(index: usize) -> DubHandle {
    DubHandle {
        project: (index + 1).to_string(),
        language: None,
    }
}

impl Dubber for FakeDubber {
    fn order(&self, _key: &ApiKey, request: &DubRequest<'_>) -> Result<DubHandle, ProviderFailure> {
        if let Some(failure) = self.refuses.lock().unwrap().clone() {
            return Err(failure);
        }
        let mut taken = self.taken.lock().unwrap();
        taken.push(Taken {
            audio: request.audio.to_vec(),
            file_name: request.file_name.to_owned(),
            language: request.language,
            reference: request.reference.to_owned(),
            forgotten: false,
        });
        match self.loses.lock().unwrap().take() {
            Some(failure) => Err(failure),
            None => Ok(handle(taken.len() - 1)),
        }
    }

    fn find(&self, _key: &ApiKey, reference: &str) -> Result<Option<DubHandle>, ProviderFailure> {
        if *self.hides.lock().unwrap() {
            return Ok(None);
        }
        let taken = self.taken.lock().unwrap();
        Ok((taken.iter())
            .position(|order| order.reference == reference && !order.forgotten)
            .map(handle))
    }

    fn look(&self, _key: &ApiKey, dub: &DubHandle) -> Result<DubStanding, ProviderFailure> {
        assert!(!self.taken.lock().unwrap()[self.of(dub)].forgotten);
        let mut standings = self.standings.lock().unwrap();
        match standings.is_empty() {
            true => Ok(DubStanding::Done),
            false => standings.remove(0),
        }
    }

    fn again(
        &self,
        _key: &ApiKey,
        dub: &DubHandle,
        _language: ContentLanguage,
    ) -> Result<DubHandle, ProviderFailure> {
        *self.agains.lock().unwrap() += 1;
        Ok(dub.clone())
    }

    fn fetch(&self, _key: &ApiKey, dub: &DubHandle) -> Result<MadeDub, ProviderFailure> {
        let taken = self.taken.lock().unwrap()[self.of(dub)].clone();
        Ok(MadeDub {
            audio: echo(&taken.audio, |sample| sample * -3),
            lines: vec![DubbedLine {
                text: format!("dubbed into {}", taken.language.code()),
                start: Duration::ZERO,
                end: sound_of(&taken.audio).duration(),
            }],
            model: "dubbing_v2.5".into(),
        })
    }

    fn forget(&self, _key: &ApiKey, dub: &DubHandle) -> Result<(), ProviderFailure> {
        self.taken.lock().unwrap()[self.of(dub)].forgotten = true;
        Ok(())
    }

    fn wait(&self, _looks: u32) -> Duration {
        Duration::from_millis(1)
    }
}
