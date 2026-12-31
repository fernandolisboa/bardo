//! What a run's calls should cost by the rate table, for the table *what
//! each provider should have billed*.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Context as _;
use bardo_domain::{Meter, Metered, Provider, Rate, RateTable};

use super::run::Billed;

pub struct Rates(RateTable);

impl Rates {
    /// The rates Bardo ships.
    pub fn read(root: &Path) -> anyhow::Result<Self> {
        let file = root.join("crates/app/data/rates.toml");
        let table: BTreeMap<String, BTreeMap<String, BTreeMap<String, String>>> =
            toml::from_str(&std::fs::read_to_string(&file)?)
                .with_context(|| format!("reading {}", file.display()))?;
        let mut rates = Vec::new();
        for (provider, models) in table {
            let provider = Provider::ALL
                .into_iter()
                .find(|one| one.code() == provider)
                .with_context(|| format!("{provider} is no provider"))?;
            for (model, prices) in models {
                for (meter, price) in prices {
                    let known = Meter::ALL
                        .into_iter()
                        .find(|one| one.code() == meter)
                        .with_context(|| format!("{meter} is no meter"))?;
                    rates.push(
                        Rate::new(provider, &model, known, &price)
                            .map_err(|error| anyhow::anyhow!("{model}: {error:?}"))?,
                    );
                }
            }
        }
        Ok(Self(RateTable::new(rates)))
    }

    pub fn price(&self, provider: Provider, model: &str, used: &Metered) -> Option<f64> {
        self.0
            .price(provider, model, used)
            .map(|money| money.micros() as f64 / 1e6)
    }
}

pub fn meters(used: &Metered) -> BTreeMap<String, u64> {
    Meter::ALL
        .into_iter()
        .map(|meter| (meter.code().to_owned(), used.get(meter)))
        .filter(|(_, value)| *value > 0)
        .collect()
}

/// The table M14 compares with each provider's usage page.
pub fn table(billed: &[Billed], day: &str) -> String {
    let mut out = format!(
        "# What each provider should have billed on {day}\n\nCompare each account's usage page \
         for the day with its rows. A difference above 15% is a finding.\n"
    );
    let mut accounts: Vec<&str> = billed.iter().map(|one| one.provider.as_str()).collect();
    accounts.sort_unstable();
    accounts.dedup();
    for account in accounts {
        let rows: Vec<&Billed> = billed.iter().filter(|b| b.provider == account).collect();
        let total: f64 = rows.iter().filter_map(|row| row.usd).sum();
        let _ = write!(
            out,
            "\n## {account}: US$ {total:.2}\n\n| Step | Model | What | Used | US$ |\n| --- | \
             --- | --- | --- | ---: |\n"
        );
        for row in rows {
            let used: Vec<String> = row
                .used
                .iter()
                .map(|(meter, value)| format!("{value} {}", meter.replace('_', " ")))
                .collect();
            let usd = row
                .usd
                .map_or("no rate".into(), |usd| format!("{usd:.4}"));
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {usd} |",
                row.step,
                row.model,
                row.what,
                used.join(", ")
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_priced_as_bardo_prices_it() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let rates = Rates::read(root).unwrap();
        let five = Metered::video_seconds(5);
        let usd = rates.price(Provider::Kling, "kling-3.0/720p", &five);
        assert_eq!(usd, Some(0.42));
        let row = Billed {
            step: "kling-clip".into(),
            provider: "kling".into(),
            model: "kling-3.0/720p".into(),
            what: "one clip".into(),
            used: meters(&five),
            usd,
        };
        let text = table(&[row], "2027-01-31");
        assert!(text.contains("## kling: US$ 0.42"), "{text}");
        assert!(text.contains("| 5 video seconds | 0.4200 |"), "{text}");
    }
}
