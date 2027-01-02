//! What Bardo sent, as a person reads it: every address a run asked, what
//! its bodies may never hold, and the addresses the whole pass can ask
//! with the words of the privacy policy that name them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Context as _;
use bardo_domain::Provider;
use bardo_replay::{NEVER_SENT, entries};
use serde::Deserialize;

/// The user's name counts from this many letters: a shorter one is in
/// other words.
const LONG_ENOUGH: usize = 5;

/// Writes beside the recordings what no body of the run may hold: the
/// user's folder and name, where the run's and the repository's files are,
/// where temporary ones go, and the made-up key of any provider.
pub fn never_sent(cassettes: &Path) -> anyhow::Result<()> {
    let variable = |name: &str| std::env::var(name).ok().filter(|held| !held.is_empty());
    let mut texts: Vec<String> = ["USERPROFILE", "HOME", "TEMP", "TMP"]
        .into_iter()
        .filter_map(variable)
        .filter(|home| home.len() >= LONG_ENOUGH)
        .collect();
    texts.extend(
        ["USERNAME", "USER"]
            .into_iter()
            .filter_map(variable)
            .filter(|name| name.chars().count() >= LONG_ENOUGH),
    );
    if let Some(run) = std::path::absolute(cassettes)?.parent() {
        texts.push(run.to_string_lossy().into_owned());
    }
    texts.push(std::env::current_dir()?.to_string_lossy().into_owned());
    // The keys of more than one part: see `fixture_key`. BytePlus's access
    // key id (`e2e-ak-`) is no secret: the signed links of the files it is
    // given to read carry it.
    texts.extend(["e2e-key-id-", "e2e-key-secret-", "e2e-sk-"].map(str::to_owned));
    texts.extend(Provider::with_keys().map(|provider| format!("e2e-{}-key-", provider.code())));
    write(cassettes, &texts)
}

/// Adds `texts` to the list: what the journey knows is another project's.
pub fn never_send(cassettes: &Path, texts: &[&str]) -> anyhow::Result<()> {
    let mut all = list(cassettes);
    all.extend(texts.iter().map(|text| (*text).to_owned()));
    write(cassettes, &all)
}

fn list(cassettes: &Path) -> Vec<String> {
    let held = std::fs::read_to_string(cassettes.join(NEVER_SENT)).unwrap_or_default();
    held.lines().map(str::to_owned).collect()
}

fn write(cassettes: &Path, texts: &[String]) -> anyhow::Result<()> {
    std::fs::write(cassettes.join(NEVER_SENT), texts.join("\n") + "\n")
        .with_context(|| format!("writing {NEVER_SENT}"))
}

/// Every address the run in `cassettes` asked, how many times and how
/// much was sent, and whether a body held what none may.
pub fn sent(cassettes: &Path) -> anyhow::Result<String> {
    let mut asked: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let all = entries(cassettes)?;
    for entry in &all {
        let (times, bytes) = asked.entry(entry.address()).or_default();
        *times += 1;
        *bytes += entry.body_bytes;
    }
    let mut said = format!("Bardo asked {} times:\n", all.len());
    for (address, (times, bytes)) in asked {
        writeln!(said, "  {address}  x{times}, {bytes} bytes sent")?;
    }
    let holding: Vec<_> = all.iter().filter(|entry| !entry.holds.is_empty()).collect();
    writeln!(
        said,
        "\nLooked for in every body, whole, files and pictures included:"
    )?;
    for text in list(cassettes) {
        writeln!(said, "  {text}")?;
    }
    writeln!(said, "  the place a picture or a video was taken (GPS)")?;
    writeln!(said, "\nBodies that held any of it: {}", holding.len())?;
    for entry in holding {
        writeln!(said, "  {}: {}", entry.address(), entry.holds.join(", "))?;
    }
    Ok(said)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Addresses {
    address: Vec<Address>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Address {
    host: String,
    asked_for: String,
    policy: String,
}

fn addresses(root: &Path) -> anyhow::Result<Vec<Address>> {
    let text = std::fs::read_to_string(root.join("e2e/qa/addresses.toml"))?;
    Ok(toml::from_str::<Addresses>(&text)?.address)
}

/// Every address the pass can ask, what for, and the policy's words.
pub fn named(root: &Path) -> anyhow::Result<String> {
    let mut said = String::from(
        "Every address the recordings of the pass answer for. A request to any other fails its journey.\n",
    );
    for one in addresses(root)? {
        write!(
            said,
            "\n{}\n  asked for: {}\n  the privacy policy: {}\n",
            one.host, one.asked_for, one.policy
        )?;
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use bardo_replay::Library;

    use super::*;

    #[test]
    fn the_privacy_policy_names_every_address_a_recording_answers_for() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let policy = std::fs::read_to_string(root.join("docs/guide/en-US/privacy.md")).unwrap();
        let listed = addresses(root).unwrap();
        for one in &listed {
            assert!(
                policy.contains(&one.policy),
                "{}: the policy does not say {:?}",
                one.host,
                one.policy
            );
        }
        let listed: BTreeSet<&str> = listed.iter().map(|one| one.host.as_str()).collect();
        let library = Library::read(root).unwrap();
        let recorded: BTreeSet<&str> = library
            .cassettes
            .cassette
            .iter()
            .flat_map(|cassette| &cassette.step)
            .filter_map(|step| step.host.as_deref())
            // No network at all: every address, and no answer.
            .filter(|host| *host != "{host...}")
            .collect();
        assert_eq!(
            listed, recorded,
            "e2e/qa/addresses.toml and the recordings' hosts"
        );
    }
}
