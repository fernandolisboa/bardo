//! Who does the AI checks of what was written (#787, ADR-0061 point 13):
//! the dossier check of a script, the claims check of an ad's script and
//! post texts, and the review of found media.
//!
//! The choice itself is resolved with the writer's
//! ([`crate::video_models`]) and stands for a check through
//! [`AiChoiceHandle::checking`]. Here is what a check asks before it
//! starts and as it runs: the checker's own key, and a model its provider
//! still offers. A checker that cannot check stops the work and says so; no
//! other model checks in its place, not even the one that writes.

use bardo_domain::{
    ApiKey, Checker, JobFailure, JobFailureKind, ProfileId, ProjectId, Provider, SecretStore,
    TextProvider,
};

use crate::costs::{PlannedCall, Role};
use crate::text_choice::{AiChoiceHandle, Writing, checking_now, offered, writing_now};
use crate::{Bardo, CheckerOption, KeyState, Text};

/// Why the model picked for the AI checks cannot do them now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CheckerError {
    #[error("no key is saved for {0}, which does the AI checks")]
    MissingKey(TextProvider),
    /// Its provider offers the model no more, and names none in its place.
    #[error("the model of {0} picked for the AI checks is no longer offered")]
    Gone(TextProvider),
}

impl CheckerError {
    /// What a screen says of a start it stopped.
    pub fn message(self) -> Text {
        match self {
            CheckerError::MissingKey(provider) => Text::CheckerMissingKey(provider),
            CheckerError::Gone(provider) => Text::CheckerGone(provider),
        }
    }
}

/// What a check that cannot start lacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CheckHeld {
    /// The writer's key, while the writer checks.
    WriterKey,
    Checker(CheckerError),
}

/// Has this thread check, and reads the key the check is paid with, until
/// the guard is dropped. What the check costs and who answers it are read
/// under the same guard, so they cannot be another's.
pub(crate) fn start_checking(
    choice: &AiChoiceHandle,
    secrets: &dyn SecretStore,
    owner: ProfileId,
) -> Result<(Writing, ApiKey), JobFailure> {
    let checking = choice.checking();
    let key = secrets
        .get(owner, Provider::Claude)
        .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?
        .ok_or_else(|| {
            JobFailure::new(
                JobFailureKind::MissingKey,
                if checking_now() {
                    format!(
                        "no {} key is saved for the AI checks: save it, or set AI checks to Same as the writer",
                        choice.text().provider().code()
                    )
                } else {
                    "no key is saved for the text provider".to_owned()
                },
            )
        })?;
    Ok((checking, key))
}

impl Bardo {
    /// Whether the checks of the video this thread works for can be done
    /// now with the keys of `payer`.
    pub(crate) fn checker_ready(&self, payer: Option<ProjectId>) -> Result<(), CheckHeld> {
        let _checking = self.claude_route.choice.checking();
        if let Some(model) = writing_now().filter(|_| checking_now())
            && offered(&model).is_none()
        {
            return Err(CheckHeld::Checker(CheckerError::Gone(model.provider())));
        }
        if self.key_state_for(payer, Provider::Claude) != KeyState::NotSet {
            return Ok(());
        }
        Err(if checking_now() {
            CheckHeld::Checker(CheckerError::MissingKey(self.claude_route.choice.text()))
        } else {
            CheckHeld::WriterKey
        })
    }

    /// Why `checker` could not check now, for the places it is picked at:
    /// its model is no longer offered, or `options` says its key is not
    /// saved. The writer's own key is the text model's to speak of.
    pub fn checker_held(
        &self,
        checker: &Checker,
        options: &[CheckerOption],
    ) -> Option<CheckerError> {
        let model = checker.model()?;
        if !self.offers_checker(checker) {
            return Some(CheckerError::Gone(model.provider()));
        }
        options
            .iter()
            .any(|option| option.model == *model && !option.ready)
            .then(|| CheckerError::MissingKey(model.provider()))
    }

    /// [`Self::checker_ready`] for work that writes and then checks: said
    /// before any of it is sent, and nothing asked when `calls` check
    /// nothing. An AI review that follows by itself (#790) is not asked
    /// about: what it lacks is said once the work ends, and stops nothing.
    pub(crate) fn checks_ready(
        &self,
        payer: Option<ProjectId>,
        calls: &[PlannedCall],
    ) -> Result<(), CheckHeld> {
        if calls.iter().any(|call| {
            call.role == Role::Checks && !crate::content_review::pays_a_review(call.purpose)
        }) {
            self.checker_ready(payer)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
