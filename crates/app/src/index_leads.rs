//! Settings › Dossier, *Index leads* (#672, ADR-0063): which indexes of
//! primary sources a dossier's research looks up before each pass. The
//! lookups are Firecrawl's and free; a switch only counts while a
//! Firecrawl key is saved, so without one research is what it always was.

use bardo_domain::{IndexKind, IndexSwitches, ProjectId, Provider};

use crate::{AppError, Bardo, KeyState};

impl Bardo {
    /// The switches as the user left them, whether or not a key is saved.
    pub fn index_leads(&self) -> IndexSwitches {
        self.profile.index_leads
    }

    /// Whether a Firecrawl key is saved, the app's or the open project's
    /// own: what the switches need to count. A project with its own key
    /// looks the indexes up with it, so its switches must answer too.
    pub fn index_leads_key_saved(&self) -> bool {
        let open = self.open_project_id().ok().flatten();
        self.provider_key(Provider::Firecrawl).state != KeyState::NotSet
            || self.saved_key_state_for(open, Provider::Firecrawl) != KeyState::NotSet
    }

    /// Whether lookups in `index` are made: switched on, with a key.
    pub fn index_lead_on(&self, index: IndexKind) -> bool {
        self.index_leads_key_saved() && self.profile.index_leads.is_on(index)
    }

    /// Turns the lookups in `index` on or off and remembers it. On
    /// failure the switch stays.
    pub fn set_index_lead(&mut self, index: IndexKind, on: bool) -> Result<(), AppError> {
        self.set_index_leads(self.profile.index_leads.with(index, on))
    }

    /// Sets both switches at once (a settings file's).
    pub fn set_index_leads(&mut self, switches: IndexSwitches) -> Result<(), AppError> {
        if switches == self.profile.index_leads {
            return Ok(());
        }
        let updated = bardo_domain::UserProfile {
            index_leads: switches,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// The indexes a research for `project` looks up before each pass:
    /// those switched on, while the key such work would use for Firecrawl
    /// (the project's own, else the app's) is saved. Empty otherwise.
    pub(crate) fn index_leads_for(&self, project: Option<ProjectId>) -> Vec<IndexKind> {
        if self.saved_key_state_for(project, Provider::Firecrawl) == KeyState::NotSet {
            return Vec::new();
        }
        self.profile.index_leads.on()
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{IndexKind, IndexSwitches, Provider};

    use crate::narrations::tests::Harness;

    #[test]
    fn the_switches_count_only_with_a_key_saved() {
        let h = Harness::new();
        let mut app = h.start();
        assert_eq!(app.index_leads(), IndexSwitches::default());
        assert!(!app.index_leads_key_saved());
        assert!(!app.index_lead_on(IndexKind::Papers));
        assert!(app.index_leads_for(None).is_empty());

        app.save_provider_key(Provider::Firecrawl, "fc-0123456789abcdef")
            .unwrap();
        assert!(app.index_lead_on(IndexKind::Papers));
        assert_eq!(app.index_leads_for(None), IndexKind::ALL.to_vec());

        app.set_index_lead(IndexKind::Papers, false).unwrap();
        assert!(!app.index_lead_on(IndexKind::Papers));
        assert_eq!(app.index_leads_for(None), vec![IndexKind::Government]);

        // Kept across a start.
        drop(app);
        let mut app = h.start();
        assert!(!app.index_leads().papers);
        app.remove_provider_key(Provider::Firecrawl).unwrap();
        assert!(app.index_leads_for(None).is_empty());
        // The switch is remembered for when a key is saved again.
        assert!(app.index_leads().government);
    }
}
