//! A profile's custom media banks (#443, migration 0108).

use bardo_domain::{
    BankDescription, CustomBank, CustomBankId, CustomBankRepository, DescriptionSyntax, ProfileId,
    RepositoryError,
};
use rusqlite::params;
use uuid::Uuid;

use crate::{Database, boxed, from_unix_millis, to_unix_millis};

impl CustomBankRepository for Database {
    fn custom_banks(&self, owner: ProfileId) -> Result<Vec<CustomBank>, RepositoryError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT id, description, tested, added_at FROM custom_bank
                 WHERE profile_id = ?1 ORDER BY name COLLATE NOCASE",
            )
            .map_err(boxed)?;
        let rows = statement
            .query_map(params![owner.to_string()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)? == 1,
                    row.get::<_, i64>(3)?,
                ))
            })
            .map_err(boxed)?;
        let mut banks = Vec::new();
        for row in rows {
            let (id, text, tested, added_at) = row.map_err(boxed)?;
            let id = Uuid::parse_str(&id).map_err(boxed)?;
            // Read and validated again: a description a later build no
            // longer accepts is left out rather than searched.
            match BankDescription::read(text.as_bytes(), DescriptionSyntax::Yaml) {
                Ok(description) => banks.push(CustomBank {
                    id: CustomBankId::from(id),
                    owner,
                    description,
                    tested,
                    added_at: from_unix_millis(added_at),
                }),
                Err(error) => tracing::warn!("a stored custom bank is not read: {error}"),
            }
        }
        Ok(banks)
    }

    fn save_custom_bank(&self, bank: &CustomBank) -> Result<(), RepositoryError> {
        self.conn()
            .execute(
                "INSERT INTO custom_bank (id, profile_id, name, description, tested, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (profile_id, id) DO UPDATE SET name = ?3, description = ?4, tested = ?5,
                     added_at = ?6
                 WHERE profile_id = ?2",
                params![
                    bank.id.to_string(),
                    bank.owner.to_string(),
                    bank.description.name,
                    bank.description.to_yaml(),
                    i64::from(bank.tested),
                    to_unix_millis(bank.added_at),
                ],
            )
            .map_err(boxed)?;
        Ok(())
    }

    fn remove_custom_bank(
        &self,
        owner: ProfileId,
        id: CustomBankId,
    ) -> Result<(), RepositoryError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(boxed)?;
        tx.execute(
            "DELETE FROM custom_bank WHERE id = ?1 AND profile_id = ?2",
            params![id.to_string(), owner.to_string()],
        )
        .map_err(boxed)?;
        tx.execute(
            "DELETE FROM media_bank_switch WHERE profile_id = ?1 AND bank = ?2",
            params![owner.to_string(), bardo_domain::BankCode::Custom(id).code()],
        )
        .map_err(boxed)?;
        tx.commit().map_err(boxed)?;
        Ok(())
    }

    fn mark_custom_bank_tested(
        &self,
        owner: ProfileId,
        id: CustomBankId,
        description: &BankDescription,
    ) -> Result<bool, RepositoryError> {
        let changed = self
            .conn()
            .execute(
                "UPDATE custom_bank SET tested = 1
                 WHERE id = ?1 AND profile_id = ?2 AND description = ?3",
                params![id.to_string(), owner.to_string(), description.to_yaml()],
            )
            .map_err(boxed)?;
        Ok(changed == 1)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{BankCode, MediaPoolRepository};

    use super::*;
    use crate::media::tests::project;

    const EXAMPLE: &str = include_str!("../../domain/src/bank_description/example.yaml");

    fn bank(owner: ProfileId, name: &str) -> CustomBank {
        let mut description =
            BankDescription::read(EXAMPLE.as_bytes(), DescriptionSyntax::Yaml).unwrap();
        description.name = name.to_owned();
        CustomBank {
            id: CustomBankId::new(),
            owner,
            description,
            tested: false,
            added_at: SystemTime::UNIX_EPOCH + Duration::from_millis(5_000),
        }
    }

    #[test]
    fn custom_banks_round_trip_by_name() {
        let db = Database::open_in_memory().unwrap();
        let owner = project(&db).owner;
        let zebra = bank(owner, "Zebra Archive");
        let alpha = bank(owner, "alpha archive");
        db.save_custom_bank(&zebra).unwrap();
        db.save_custom_bank(&alpha).unwrap();
        assert_eq!(db.custom_banks(owner).unwrap(), vec![alpha.clone(), zebra]);
        // A second bank of one name, in any case, is refused.
        assert!(db.save_custom_bank(&bank(owner, "ALPHA ARCHIVE")).is_err());
        // A new version replaces it under its id.
        let mut newer = alpha.clone();
        newer.description.version = 2;
        db.save_custom_bank(&newer).unwrap();
        assert_eq!(db.custom_banks(owner).unwrap()[0].description.version, 2);
    }

    #[test]
    fn a_test_marks_only_the_description_it_ran_on() {
        let db = Database::open_in_memory().unwrap();
        let owner = project(&db).owner;
        let held = bank(owner, "Example Archive");
        db.save_custom_bank(&held).unwrap();
        let mut replaced = held.clone();
        replaced.description.version = 2;
        assert!(
            !db.mark_custom_bank_tested(owner, held.id, &replaced.description)
                .unwrap()
        );
        assert!(
            db.mark_custom_bank_tested(owner, held.id, &held.description)
                .unwrap()
        );
        assert!(db.custom_banks(owner).unwrap()[0].tested);
    }

    #[test]
    fn removing_a_bank_takes_its_switch() {
        let db = Database::open_in_memory().unwrap();
        let owner = project(&db).owner;
        let held = bank(owner, "Example Archive");
        db.save_custom_bank(&held).unwrap();
        db.set_bank_switch(owner, held.code(), true).unwrap();
        db.set_bank_switch(owner, BankCode::Nasa, false).unwrap();
        assert_eq!(db.bank_switches(owner).unwrap().len(), 2);
        db.remove_custom_bank(owner, held.id).unwrap();
        db.remove_custom_bank(owner, held.id).unwrap();
        assert!(db.custom_banks(owner).unwrap().is_empty());
        assert_eq!(
            db.bank_switches(owner).unwrap(),
            vec![(BankCode::Nasa, false)]
        );
    }
}
