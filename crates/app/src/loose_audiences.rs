//! Loose audiences (#692, ADR-0064): who a loose ad of a global product
//! speaks to, described by the user on the product's *Ad angles* tab. A
//! product may keep several; each keeps its own angles. Only a global
//! product takes them, and only a global narrator may speak to one.
//!
//! Deleting an audience takes its angles along. It is refused while its
//! angle work is queued or running, and while one of its approved angles
//! has a video: that video's brief names the angle.

use std::time::SystemTime;

use bardo_domain::{
    AdRepository as _, AngleTarget, LooseAudience, LooseAudienceDraft, LooseAudienceFieldError,
    LooseAudienceId, Persona, PersonaId, Product, ProductId, ProjectId, RepositoryError,
    ThemeStatus,
};

use crate::{Bardo, Text};

#[derive(Debug, thiserror::Error)]
pub enum LooseAudienceError {
    /// The typed audience breaks one or more rules; the form shows each.
    #[error("invalid audience: {0:?}")]
    Invalid(Vec<LooseAudienceFieldError>),
    #[error("product not found")]
    ProductNotFound,
    /// A project's own product cannot reach a loose video.
    #[error("the product is a project's own")]
    NotGlobal,
    #[error("audience not found")]
    NotFound,
    /// The narrator is gone, or is a project's own.
    #[error("the narrator is not a global one")]
    NarratorNotGlobal,
    /// Angles are being proposed or ranked for the audience.
    #[error("angle work of the audience is under way")]
    Busy,
    /// An approved angle of the audience has a video.
    #[error("an approved angle of the audience has a video")]
    HasVideo,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl LooseAudienceError {
    /// What the form says.
    pub fn message(&self) -> Text {
        match self {
            LooseAudienceError::Invalid(errors) => {
                errors.first().map_or(Text::LooseAudienceNotSaved, |error| {
                    Text::LooseAudienceFieldError(*error)
                })
            }
            LooseAudienceError::ProductNotFound => Text::ProductNotFound,
            LooseAudienceError::NotGlobal => Text::LooseAudienceNotGlobal,
            LooseAudienceError::NotFound => Text::LooseAudienceNotFound,
            LooseAudienceError::NarratorNotGlobal => Text::LooseAudienceNarratorNotGlobal,
            LooseAudienceError::Busy => Text::LooseAudienceBusy,
            LooseAudienceError::HasVideo => Text::LooseAudienceHasVideo,
            LooseAudienceError::Repository(_) => Text::LooseAudienceNotSaved,
        }
    }

    pub fn field_errors(&self) -> &[LooseAudienceFieldError] {
        match self {
            LooseAudienceError::Invalid(errors) => errors,
            _ => &[],
        }
    }
}

impl Bardo {
    /// A global product of the profile: only those take loose audiences.
    fn audience_product(&self, id: ProductId) -> Result<Product, LooseAudienceError> {
        let product = self
            .products
            .get(id)?
            .filter(|product| product.owner == self.profile.id)
            .ok_or(LooseAudienceError::ProductNotFound)?;
        if product.owner_project.is_some() {
            return Err(LooseAudienceError::NotGlobal);
        }
        Ok(product)
    }

    fn own_audience(&self, id: LooseAudienceId) -> Result<LooseAudience, LooseAudienceError> {
        self.ads
            .audience(id)?
            .filter(|audience| audience.owner == self.profile.id)
            .ok_or(LooseAudienceError::NotFound)
    }

    /// The narrators a loose audience may name: the global ones, by name.
    pub fn audience_narrators(&self) -> Result<Vec<Persona>, RepositoryError> {
        let mut narrators: Vec<Persona> = self
            .personas
            .list(self.profile.id)?
            .into_iter()
            .filter(Persona::is_global)
            .collect();
        narrators.sort_by_key(|persona| persona.details.name().to_lowercase());
        Ok(narrators)
    }

    /// What a new audience of `product` starts as: the product's *Who it
    /// is for*, and a new channel's language and country.
    pub fn new_audience_draft(
        &self,
        product: ProductId,
    ) -> Result<LooseAudienceDraft, LooseAudienceError> {
        let product = self.audience_product(product)?;
        Ok(LooseAudienceDraft::starting(product.brief.audience()))
    }

    /// Checks what only the profile can say about a draft: the name free
    /// among the product's other audiences, the narrator a global one.
    fn check_audience(
        &self,
        product: ProductId,
        draft: &LooseAudienceDraft,
        apart_from: Option<LooseAudienceId>,
        checked: Result<LooseAudience, Vec<LooseAudienceFieldError>>,
    ) -> Result<LooseAudience, LooseAudienceError> {
        let mut errors = checked.as_ref().err().cloned().unwrap_or_default();
        let taken = self
            .ads
            .audiences(product)?
            .iter()
            .any(|other| Some(other.id) != apart_from && other.same_name(&draft.name));
        if taken && !draft.name.trim().is_empty() {
            errors.push(LooseAudienceFieldError::NameTaken);
        }
        if !errors.is_empty() {
            errors.sort_by_key(|error| {
                LooseAudienceFieldError::ALL
                    .iter()
                    .position(|known| known == error)
            });
            return Err(LooseAudienceError::Invalid(errors));
        }
        let audience = checked.map_err(LooseAudienceError::Invalid)?;
        if let Some(narrator) = draft.narrator {
            self.ensure_global_narrator(narrator)?;
        }
        Ok(audience)
    }

    pub(crate) fn ensure_global_narrator(&self, id: PersonaId) -> Result<(), LooseAudienceError> {
        self.personas
            .get(id)?
            .filter(|persona| persona.owner == self.profile.id && persona.is_global())
            .map(|_| ())
            .ok_or(LooseAudienceError::NarratorNotGlobal)
    }

    /// Adds a loose audience to a global product.
    pub fn create_audience(
        &self,
        product: ProductId,
        draft: &LooseAudienceDraft,
    ) -> Result<LooseAudience, LooseAudienceError> {
        let product = self.audience_product(product)?;
        let now = crate::publications::whole_millis(SystemTime::now());
        let checked = LooseAudience::new(self.profile.id, product.id, draft, now);
        let audience = self.check_audience(product.id, draft, None, checked)?;
        self.ads.save_audience(&audience)?;
        tracing::info!("added a loose audience");
        Ok(audience)
    }

    /// Replaces what an audience says. Angles already proposed keep their
    /// words and ranking; a loose ad already started keeps its settings.
    pub fn edit_audience(
        &self,
        id: LooseAudienceId,
        draft: &LooseAudienceDraft,
    ) -> Result<LooseAudience, LooseAudienceError> {
        let mut audience = self.own_audience(id)?;
        // A project's own product keeps a carried audience as history.
        self.audience_product(audience.product)?;
        let checked = audience.edit(draft).map(|()| audience.clone());
        let audience = self.check_audience(audience.product, draft, Some(id), checked)?;
        self.ads.save_audience(&audience)?;
        Ok(audience)
    }

    /// Why `audience` cannot be deleted now, if anything stands in the
    /// way: its angle work at work, or an approved angle whose video is
    /// there (loose or moved, archived or not).
    pub fn audience_delete_block(
        &self,
        audience: &LooseAudience,
    ) -> Result<Option<LooseAudienceError>, LooseAudienceError> {
        let target = AngleTarget::Audience(audience.id);
        if self.work_busy(&Self::ad_angles_work(audience.product, target)) {
            return Ok(Some(LooseAudienceError::Busy));
        }
        for angle in self.ads.angles(audience.product, target)? {
            if angle.status() == ThemeStatus::Approved && self.ads.angle_video(angle.id)?.is_some()
            {
                return Ok(Some(LooseAudienceError::HasVideo));
            }
        }
        Ok(None)
    }

    /// Deletes an audience with all its angles, unless something stands in
    /// the way ([`Bardo::audience_delete_block`]).
    pub fn delete_audience(&self, id: LooseAudienceId) -> Result<(), LooseAudienceError> {
        let audience = self.own_audience(id)?;
        if let Some(block) = self.audience_delete_block(&audience)? {
            return Err(block);
        }
        self.ads.delete_audience(id)?;
        tracing::info!("deleted a loose audience and its angles");
        Ok(())
    }

    /// Every loose audience of the profile that names `narrator`, with its
    /// product's name, for the narrator's uses.
    pub(crate) fn audiences_of_narrator(
        &self,
        narrator: PersonaId,
    ) -> Result<Vec<(Option<ProjectId>, String, LooseAudience)>, RepositoryError> {
        let mut found = Vec::new();
        for audience in self.ads.all_audiences(self.profile.id)? {
            if audience.narrator != Some(narrator) {
                continue;
            }
            let product = self.products.get(audience.product)?;
            let project = product.as_ref().and_then(|product| product.owner_project);
            let name = product
                .map(|product| product.brief.name().to_owned())
                .unwrap_or_default();
            found.push((project, name, audience));
        }
        Ok(found)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bardo_domain::{
        ContentLanguage, Country, PersonaDraft, ProductDraft, ProjectColor, ProjectDraft,
    };

    use super::*;
    use crate::ad_angles::testing::{product, start, suggest};
    use crate::scenes::tests::Harness;

    fn draft(name: &str) -> LooseAudienceDraft {
        LooseAudienceDraft {
            name: name.into(),
            who: "Students in Brazil who write by hand".into(),
            language: ContentLanguage::Portuguese,
            country: Country::Brazil,
            narrator: None,
        }
    }

    pub(crate) fn persona_draft(name: &str) -> PersonaDraft {
        PersonaDraft {
            name: name.into(),
            voice: Some(bardo_domain::VoiceRef::elevenlabs("voice01", "Voice").unwrap()),
            tone: String::new(),
            script_style: String::new(),
            presets: bardo_domain::GenerationPresets::default(),
            realistic_voice: false,
        }
    }

    pub(crate) fn narrator(app: &Bardo, name: &str) -> Persona {
        app.create_persona(persona_draft(name)).unwrap()
    }

    #[test]
    fn a_new_audience_starts_from_the_products_who_it_is_for() {
        let h = Harness::new();
        let app = start(&h);
        let product = product(&app);
        let starting = app.new_audience_draft(product.id).unwrap();
        assert_eq!(starting.who, "Students who write by hand");
        assert!(starting.name.is_empty());
    }

    #[test]
    fn audiences_are_checked_named_once_per_product_and_edited() {
        let h = Harness::new();
        let app = start(&h);
        let product = product(&app);
        let audience = app
            .create_audience(product.id, &draft("Estudantes"))
            .unwrap();
        assert_eq!(
            app.ads.audiences(product.id).unwrap(),
            std::slice::from_ref(&audience)
        );

        let error = app
            .create_audience(product.id, &draft("  ESTUDANTES "))
            .unwrap_err();
        assert_eq!(error.field_errors(), [LooseAudienceFieldError::NameTaken]);
        let error = app
            .create_audience(
                product.id,
                &LooseAudienceDraft {
                    who: String::new(),
                    ..draft("")
                },
            )
            .unwrap_err();
        assert_eq!(
            error.field_errors(),
            [
                LooseAudienceFieldError::NameRequired,
                LooseAudienceFieldError::WhoRequired
            ]
        );

        // Its own name is no clash when edited.
        let edited = app
            .edit_audience(
                audience.id,
                &LooseAudienceDraft {
                    who: "Night owls".into(),
                    ..draft("estudantes")
                },
            )
            .unwrap();
        assert_eq!(edited.who(), "Night owls");
        assert_eq!(edited.name(), "estudantes");
    }

    #[test]
    fn only_a_global_product_and_a_global_narrator_make_an_audience() {
        let h = Harness::new();
        let app = start(&h);
        let project = app
            .create_project(ProjectDraft {
                name: "Brand".into(),
                color: ProjectColor::Teal,
            })
            .unwrap();
        let own = app
            .create_product_in(
                Some(project.id),
                ProductDraft {
                    name: "Brand pen".into(),
                    ..crate::ad_angles::testing::draft()
                },
            )
            .unwrap();
        assert!(matches!(
            app.create_audience(own.id, &draft("Students")),
            Err(LooseAudienceError::NotGlobal)
        ));

        let product = product(&app);
        let projects_narrator = app
            .create_persona_in(Some(project.id), persona_draft("Brand voice"))
            .unwrap();
        assert!(matches!(
            app.create_audience(
                product.id,
                &LooseAudienceDraft {
                    narrator: Some(projects_narrator.id),
                    ..draft("Students")
                }
            ),
            Err(LooseAudienceError::NarratorNotGlobal)
        ));
        let global = narrator(&app, "Ana");
        let audience = app
            .create_audience(
                product.id,
                &LooseAudienceDraft {
                    narrator: Some(global.id),
                    ..draft("Students")
                },
            )
            .unwrap();
        assert_eq!(audience.narrator, Some(global.id));
        assert!(
            app.audience_narrators()
                .unwrap()
                .iter()
                .all(Persona::is_global)
        );
    }

    #[test]
    fn an_audience_is_a_use_of_its_narrator() {
        let h = Harness::new();
        let app = start(&h);
        let product = product(&app);
        let ana = narrator(&app, "Ana");
        let audience = app
            .create_audience(
                product.id,
                &LooseAudienceDraft {
                    narrator: Some(ana.id),
                    ..draft("Students")
                },
            )
            .unwrap();
        let lines: Vec<String> = app
            .persona_usage(ana.id)
            .unwrap()
            .iter()
            .map(crate::LibraryUse::line)
            .collect();
        assert_eq!(lines, ["No project › Notebook › Students"]);

        // Following the video's settings again, it is no use.
        app.edit_audience(audience.id, &draft("Students")).unwrap();
        assert!(app.persona_usage(ana.id).unwrap().is_empty());
    }

    #[test]
    fn deleting_an_audience_takes_its_angles_unless_one_has_a_video() {
        let h = Harness::new();
        let mut app = start(&h);
        let product = product(&app);
        let audience = app.create_audience(product.id, &draft("Students")).unwrap();
        suggest(&h, &app, product.id, audience.id);
        let target = AngleTarget::Audience(audience.id);
        let angles = app.ads.angles(product.id, target).unwrap();
        assert_eq!(angles.len(), 5);

        // An approved angle whose video is there holds the audience.
        let video = app.approve_loose_ad_angle(angles[0].id, None).unwrap();
        assert!(matches!(
            app.delete_audience(audience.id),
            Err(LooseAudienceError::HasVideo)
        ));
        // Not once the video is deleted.
        app.deletion(crate::Removable::Video(video.id), &video.title, true)
            .unwrap()
            .run()
            .unwrap();
        app.delete_audience(audience.id).unwrap();
        assert!(app.ads.angles(product.id, target).unwrap().is_empty());
        assert_eq!(app.ads.audience(audience.id).unwrap(), None);
    }
}
