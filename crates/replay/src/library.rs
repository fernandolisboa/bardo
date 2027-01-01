//! The repository's cassettes, and the folder of them one run plays.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail, ensure};

use crate::cassette::{Cassette, Cassettes, PlayedBy};

/// The file of cassettes in a packed folder.
pub(crate) const PACKED: &str = "cassettes.toml";

/// Every cassette of `e2e/qa/cassettes/`, one file per provider. Their
/// answers are named from the repository's root.
pub struct Library {
    root: PathBuf,
    pub cassettes: Cassettes,
}

impl Library {
    pub fn read(root: &Path) -> anyhow::Result<Self> {
        let folder = root.join("e2e/qa/cassettes");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
            .with_context(|| format!("reading {}", folder.display()))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<Result<_, _>>()?;
        files.retain(|file| file.extension().is_some_and(|kind| kind == "toml"));
        files.sort();
        let mut cassettes = Cassettes::default();
        for file in &files {
            cassettes.cassette.extend(Cassettes::read(file)?.cassette);
        }
        Ok(Self {
            root: root.to_owned(),
            cassettes,
        })
    }

    pub fn problems(&self) -> Vec<String> {
        self.cassettes.problems(&self.root)
    }

    pub fn get(&self, id: &str) -> Option<&Cassette> {
        self.cassettes.cassette.iter().find(|one| one.id == id)
    }
}

/// Writes the cassettes `wanted` names to `out`, a new folder a QA build
/// plays (`BARDO_QA_CASSETTES`), with a copy of every file they use. The
/// order given is the order they are tried in; `id:2` plays at most twice.
/// A stand-in's files go to `stand-ins/<id>/`.
pub fn pack(library: &Library, wanted: &[String], out: &Path) -> anyhow::Result<()> {
    if out.exists() {
        ensure!(
            std::fs::read_dir(out)?.next().is_none(),
            "{} is not empty: a run starts from a folder of its own",
            out.display()
        );
    }
    std::fs::create_dir_all(out)?;
    let mut packed = Cassettes::default();
    for name in wanted {
        let (id, plays) = match name.split_once(':') {
            Some((id, plays)) => (
                id,
                Some(
                    plays
                        .parse::<u32>()
                        .with_context(|| format!("{name}: how many plays?"))?,
                ),
            ),
            None => (name.as_str(), None),
        };
        let Some(cassette) = library.get(id) else {
            bail!("{id} is not a cassette of e2e/qa/cassettes");
        };
        let mut cassette = cassette.clone();
        cassette.plays = plays.or(cassette.plays);
        for (at, step) in cassette.step.iter().enumerate() {
            if let Some(from) = &step.stand_in {
                let name = Path::new(from).file_name().context("a stand-in's file")?;
                copy(
                    &library.root.join(from),
                    &out.join("stand-ins").join(id).join(name),
                )?;
            }
            for file in step
                .answer
                .iter()
                .chain(
                    step.media
                        .iter()
                        .filter(|_| !step.waits_for_a_fetch(&library.root))
                        .map(|media| &media.file),
                )
            {
                copy(&library.root.join(file), &out.join(file))
                    .with_context(|| format!("{id} step {}", at + 1))?;
            }
        }
        if cassette.player == PlayedBy::Transport {
            packed.cassette.push(cassette);
        }
    }
    let problems = packed.problems(out);
    ensure!(problems.is_empty(), "{}", problems.join("\n"));
    std::fs::write(out.join(PACKED), toml::to_string(&packed)?)?;
    Ok(())
}

fn copy(from: &Path, to: &Path) -> anyhow::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::copy(from, to).with_context(|| format!("copying {}", from.display()))?;
    Ok(())
}
