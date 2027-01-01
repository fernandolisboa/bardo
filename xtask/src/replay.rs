//! What only a QA build has stays out of every build a user gets: the
//! recorded answers (`bardo-replay`, ADR-0059) and the defects put in on
//! purpose (`bardo_app::plant`, issue #541). Every request a QA build makes passes the
//! choice between the recordings and the network.

use std::fs;
use std::path::Path;

use anyhow::{Context as _, bail};
use cargo_metadata::{DependencyKind, Metadata, Package};

const CRATE: &str = "bardo-replay";
/// The features of a QA build: recorded answers, and planted defects.
const FEATURES: [&str; 2] = ["qa-replay", "qa-plant"];
/// The end-to-end harness, never shipped, packs and checks recordings.
const HARNESS: &str = "bardo-e2e";

/// What only a QA build holds: the variable that names the recordings'
/// folder, the start of what the player says of a request, and the variable
/// that names the defects.
const MARKS: [&str; 3] = ["BARDO_QA_CASSETTES", "qa-replay: ", "BARDO_QA_PLANT"];

/// The crates that may speak HTTP, each with the one file that does. It
/// makes the choice; another door would reach the network in a QA run.
const DOORS: [(&str, &str); 2] = [
    ("bardo-ai", "crates/ai/src/http.rs"),
    ("bardo-banks", "crates/banks/src/fetcher.rs"),
];
const HTTP_CLIENTS: [&str; 9] = [
    "ureq",
    "reqwest",
    "hyper",
    "hyper-util",
    "curl",
    "isahc",
    "attohttpc",
    "minreq",
    "surf",
];

/// Everything that lets a QA build's own code into an ordinary build, or a
/// request around the player.
pub fn violations(metadata: &Metadata, workspace: &Path) -> anyhow::Result<Vec<String>> {
    let mut found = Vec::new();
    for package in metadata.workspace_packages() {
        found.extend(reached(package));
        found.extend(doors(package));
    }
    for (_, file) in DOORS {
        let path = workspace.join(file);
        if !path.is_file() {
            found.push(format!("{file} is gone: say where requests leave from now"));
        }
    }
    let crates = workspace.join("crates");
    for entry in fs::read_dir(&crates).with_context(|| format!("reading {}", crates.display()))? {
        let source = entry?.path().join("src");
        if source.is_dir() {
            stray_requests(workspace, &source, &mut found)?;
        }
    }
    found.sort();
    Ok(found)
}

/// Ways `package` holds the code of a QA build without being asked for it.
fn reached(package: &Package) -> Vec<String> {
    let name = package.name.as_str();
    if [CRATE, HARNESS].contains(&name) {
        return Vec::new();
    }
    let mut found = Vec::new();
    for dependency in &package.dependencies {
        if dependency.kind == DependencyKind::Development {
            continue;
        }
        if dependency.name == CRATE && !dependency.optional {
            found.push(format!("{name} always depends on {CRATE}"));
        }
        for feature in &dependency.features {
            if FEATURES.contains(&feature.as_str()) {
                found.push(format!(
                    "{name} turns on {feature} of {} by depending on it",
                    dependency.name
                ));
            }
        }
    }
    for (feature, turns_on) in &package.features {
        for other in turns_on {
            let asked = FEATURES
                .iter()
                .any(|qa| feature != qa && (other == qa || other.ends_with(&format!("/{qa}"))));
            let reaches = asked
                || feature != FEATURES[0]
                    && other.trim_start_matches("dep:").split(['/', '?']).next() == Some(CRATE);
            if reaches {
                found.push(format!("{name}'s feature {feature} turns on {other}"));
            }
        }
    }
    found
}

fn doors(package: &Package) -> Vec<String> {
    let name = package.name.as_str();
    if name == "xtask" {
        return Vec::new();
    }
    let door = DOORS.iter().any(|(door, _)| *door == name);
    package
        .dependencies
        .iter()
        .filter(|dependency| dependency.kind != DependencyKind::Development)
        .filter(|dependency| HTTP_CLIENTS.contains(&dependency.name.as_str()))
        // The door's own client, which `stray_requests` keeps to one file.
        .filter(|dependency| !(door && dependency.name == "ureq"))
        .map(|dependency| {
            format!(
                "{name} depends on {}: requests leave through bardo_ai::http",
                dependency.name
            )
        })
        .collect()
}

/// Files under `folder` that use an HTTP client and are no door.
fn stray_requests(workspace: &Path, folder: &Path, found: &mut Vec<String>) -> anyhow::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            stray_requests(workspace, &path, found)?;
            continue;
        }
        if path.extension().is_none_or(|kind| kind != "rs") {
            continue;
        }
        let shown = path
            .strip_prefix(workspace)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if DOORS.iter().any(|(_, door)| *door == shown) {
            continue;
        }
        let text = fs::read_to_string(&path).with_context(|| format!("reading {shown}"))?;
        let text = text.replace("\r\n", "\n");
        // Tests talk to servers of their own on the loopback.
        let text = text.split("#[cfg(test)]\nmod ").next().unwrap_or(&text);
        for around in ["ureq::", "UreqTransport"] {
            if text.contains(around) {
                found.push(format!(
                    "{shown} uses {around}: requests leave through a door"
                ));
            }
        }
    }
    Ok(())
}

/// Refuses to package a QA build.
pub fn refuse_in(program: &Path) -> anyhow::Result<()> {
    let bytes = fs::read(program).with_context(|| format!("reading {}", program.display()))?;
    for mark in MARKS {
        if bytes
            .windows(mark.len())
            .any(|piece| piece == mark.as_bytes())
        {
            bail!(
                "{} is a QA build ({mark:?} is in it): it was built with {}",
                program.display(),
                FEATURES.join(" or ")
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(json: serde_json::Value) -> Package {
        let mut whole = serde_json::json!({
            "name": "bardo-ai", "version": "0.1.0", "id": "a", "source": null,
            "dependencies": [], "targets": [], "features": {},
            "manifest_path": "/x/Cargo.toml", "authors": [], "categories": [],
            "keywords": [], "edition": "2024",
        });
        for (name, value) in json.as_object().unwrap() {
            whole[name] = value.clone();
        }
        serde_json::from_value(whole).unwrap()
    }

    fn dependency(name: &str, optional: bool, features: &[&str]) -> serde_json::Value {
        serde_json::json!({
            "name": name, "source": null, "req": "*", "kind": null, "optional": optional,
            "uses_default_features": true, "features": features, "target": null,
            "rename": null, "registry": null,
        })
    }

    #[test]
    fn the_player_behind_its_feature_is_fine() {
        let ok = package(serde_json::json!({
            "dependencies": [dependency(CRATE, true, &[]), dependency("ureq", false, &[])],
            "features": {
                "default": [], "qa-replay": ["dep:bardo-replay"],
                "qa-plant": ["bardo-app/qa-plant"],
            },
        }));
        assert!(reached(&ok).is_empty());
        assert!(doors(&ok).is_empty());
    }

    #[test]
    fn every_other_way_in_is_named() {
        for (what, said) in [
            (
                serde_json::json!({ "dependencies": [dependency(CRATE, false, &[])] }),
                "always depends",
            ),
            (
                serde_json::json!({ "dependencies": [dependency("bardo-app", false, &["qa-replay"])] }),
                "by depending on it",
            ),
            (
                serde_json::json!({ "features": { "default": ["qa-replay"], "qa-replay": [] } }),
                "default turns on qa-replay",
            ),
            (
                serde_json::json!({ "features": { "showcase": ["bardo-app/qa-replay"] } }),
                "showcase turns on bardo-app/qa-replay",
            ),
            (
                serde_json::json!({ "features": { "default": ["dep:bardo-replay"] } }),
                "default turns on dep:bardo-replay",
            ),
            (
                serde_json::json!({ "features": { "qa-replay": ["bardo-app/qa-plant"] } }),
                "qa-replay turns on bardo-app/qa-plant",
            ),
        ] {
            let found = reached(&package(what));
            assert_eq!(found.len(), 1, "{said}: {found:?}");
            assert!(found[0].contains(said), "{found:?}");
        }
    }

    #[test]
    fn another_crate_with_an_http_client_is_named() {
        let found = doors(&package(serde_json::json!({
            "name": "bardo-publish",
            "dependencies": [dependency("ureq", false, &[]), dependency("serde", false, &[])],
        })));
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("bardo-publish depends on ureq"));

        // A door has one client.
        let found = doors(&package(serde_json::json!({
            "name": "bardo-banks",
            "dependencies": [dependency("ureq", false, &[]), dependency("reqwest", false, &[])],
        })));
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("bardo-banks depends on reqwest"));
    }

    #[test]
    fn a_file_that_goes_round_the_choice_is_named() {
        let folder = tempfile::tempdir().unwrap();
        let own = "#[cfg(test)]\nmod tests { use crate::http::UreqTransport; }";
        fs::write(folder.path().join("fine.rs"), own).unwrap();
        fs::write(folder.path().join("round.rs"), "UreqTransport::new()").unwrap();
        fs::write(folder.path().join("client.rs"), "ureq::get(url)").unwrap();
        let mut found = Vec::new();
        stray_requests(folder.path(), folder.path(), &mut found).unwrap();
        found.sort();
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].starts_with("client.rs uses ureq::"));
        assert!(found[1].starts_with("round.rs uses UreqTransport"));
    }

    #[test]
    fn a_qa_build_is_not_packaged() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("bardo.exe");
        fs::write(&program, b"MZ an ordinary program").unwrap();
        refuse_in(&program).unwrap();
        for mark in MARKS {
            fs::write(&program, format!("MZ\0\0{mark}\0rest")).unwrap();
            let error = refuse_in(&program).unwrap_err().to_string();
            assert!(error.contains("QA build"), "{error}");
        }
    }

    /// The real workspace passes: `cargo xtask lint-deps` checks the same.
    #[test]
    fn this_workspace_passes() {
        let workspace = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
        let metadata = cargo_metadata::MetadataCommand::new()
            .manifest_path(workspace.join("Cargo.toml"))
            .no_deps()
            .exec()
            .unwrap();
        let found = violations(&metadata, workspace).unwrap();
        assert!(found.is_empty(), "{found:?}");
        // The names this file looks for are the ones in use.
        let player = fs::read_to_string(workspace.join("crates/replay/src/lib.rs")).unwrap();
        assert!(player.contains(&format!("{:?}", MARKS[0])));
        let player = fs::read_to_string(workspace.join("crates/replay/src/player.rs")).unwrap();
        assert!(player.contains(MARKS[1]));
        let plants = fs::read_to_string(workspace.join("crates/app/src/plant.rs")).unwrap();
        assert!(plants.contains(&format!("{:?}", MARKS[2])));
    }
}
