//! `cargo xtask build-motion-guide`: builds the C++ motion-guide engine
//! (issue #623, ADR-0062) from `native/motion-guide` into `.motion-guide`,
//! where `bardo-media` finds it through `.cargo/config.toml` and where
//! `cargo xtask package` takes it from.
//!
//! On Windows it runs `native/motion-guide/build.cmd` with MSVC (the
//! Visual Studio C++ build tools; the Windows runners have them): the
//! Direct3D 11 engine in `d3d11/`, the processor engine in `cpu/`, each
//! with `film.exe` and the Microsoft C++ runtime beside it. It is built in
//! CI, never on the user's computer. Elsewhere it builds the processor
//! engine alone with g++, for development (`cpu/film`): Bardo ships only
//! the Windows build.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, bail};

/// The built engine, at the workspace's root.
pub const OUT_DIR: &str = ".motion-guide";
/// The sources, beside the vendored engine.
pub const SOURCE_DIR: &str = "native/motion-guide";

/// The Microsoft C++ runtime the engine is built against (`/MD`), shipped
/// beside each `film.exe` as Microsoft's redistributable files.
pub const RUNTIME: [&str; 3] = ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"];

/// Each build's folder and the files Bardo needs in it (as
/// `bardo_media::cpp_guide::CppEngine::files` lists them on Windows), the
/// runtime apart.
pub const ENGINES: [(&str, &[&str]); 2] = [
    ("d3d11", &["film.exe", "Guide.dll", "preview.hlsl"]),
    ("cpu", &["film.exe", "Guide.dll"]),
];

/// The notices of what the folder ships, for the installed
/// `motion-guide\NOTICES.txt` and the third-party notices page.
pub fn notices(workspace: &Path) -> anyhow::Result<String> {
    let licence = fs::read_to_string(workspace.join(SOURCE_DIR).join("engine/LICENSE"))
        .context("reading the engine's licence")?;
    Ok(format!(
        "Motion guide (C++)\r\n\
         \r\n\
         Bardo draws motion guides with the reference engine of\r\n\
         https://github.com/cth9191/cpp-motion-guide (commit\r\n\
         59217c675c8528a8ebcd5c2c71b4d9f5f5cad00d), unchanged, built with\r\n\
         Bardo's own film that reads a guide (film_json.cpp). Its licence:\r\n\
         \r\n\
         {licence}\r\n\
         \r\n\
         msvcp140.dll, vcruntime140.dll and vcruntime140_1.dll are the\r\n\
         Microsoft Visual C++ runtime, Microsoft's redistributable files,\r\n\
         shipped unmodified under the terms of the Visual Studio licence.\r\n",
        licence = licence
            .trim()
            .replace('\n', "\r\n")
            .replace("\r\r\n", "\r\n"),
    ))
}

pub fn build(workspace: &Path) -> anyhow::Result<PathBuf> {
    let out = workspace.join(OUT_DIR);
    let partial = workspace.join(format!("{OUT_DIR}.partial"));
    if partial.exists() {
        fs::remove_dir_all(&partial)?;
    }
    fs::create_dir_all(&partial)?;
    let source = workspace.join(SOURCE_DIR);
    if cfg!(windows) {
        let status = Command::new("cmd")
            .arg("/C")
            .arg(source.join("build.cmd"))
            .arg(&partial)
            .status()
            .context("running build.cmd")?;
        if !status.success() {
            bail!("building the C++ motion-guide engine failed: {status}");
        }
        check(&partial)?;
        tidy(&partial)?;
    } else {
        let cpu = partial.join("cpu");
        fs::create_dir_all(&cpu)?;
        let status = Command::new("g++")
            .args(["-O2", "-std=c++17", "-D__declspec(x)="])
            .arg("-I")
            .arg(source.join("engine"))
            .arg(source.join("film_json.cpp"))
            .arg(source.join("engine/cpu.cpp"))
            .arg("-o")
            .arg(cpu.join("film"))
            .arg("-lpthread")
            .status()
            .context("running g++ (the processor engine, for development)")?;
        if !status.success() {
            bail!("building the processor engine with g++ failed: {status}");
        }
    }
    if out.exists() {
        fs::remove_dir_all(&out).with_context(|| format!("emptying {}", out.display()))?;
    }
    fs::rename(&partial, &out)?;
    println!("build-motion-guide: {}", out.display());
    Ok(out)
}

/// Fails unless every build holds its files and the runtime.
pub fn check(dir: &Path) -> anyhow::Result<()> {
    for (folder, files) in ENGINES {
        for name in files.iter().chain(RUNTIME.iter()) {
            let path = dir.join(folder).join(name);
            if !path.is_file() {
                bail!(
                    "{} is missing: run cargo xtask build-motion-guide on Windows",
                    path.display()
                );
            }
        }
    }
    Ok(())
}

/// Removes what the build leaves beside the files (objects, import
/// libraries), so the folder holds only what ships.
fn tidy(dir: &Path) -> anyhow::Result<()> {
    for (folder, files) in ENGINES {
        for entry in fs::read_dir(dir.join(folder))? {
            let path = entry?.path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            let ship = files.contains(&name) || RUNTIME.contains(&name);
            if path.is_file() && !ship {
                fs::remove_file(&path)?;
            }
        }
    }
    Ok(())
}

/// Copies the built engine into the staged `motion-guide` folder, with its
/// notices.
pub fn stage(built: &Path, dir: &Path, notices: &str) -> anyhow::Result<()> {
    check(built)?;
    for (folder, files) in ENGINES {
        let to = dir.join(folder);
        fs::create_dir_all(&to)?;
        for name in files.iter().chain(RUNTIME.iter()) {
            fs::copy(built.join(folder).join(name), to.join(name))
                .with_context(|| format!("copying {folder}/{name}"))?;
        }
    }
    fs::write(dir.join("NOTICES.txt"), notices)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
    }

    fn fake_build(dir: &Path) {
        for (folder, files) in ENGINES {
            fs::create_dir_all(dir.join(folder)).unwrap();
            for name in files.iter().chain(RUNTIME.iter()) {
                fs::write(dir.join(folder).join(name), name).unwrap();
            }
            fs::write(dir.join(folder).join("Guide.lib"), "lib").unwrap();
        }
    }

    #[test]
    fn the_stage_holds_both_builds_and_the_runtime() {
        let temp = tempfile::tempdir().unwrap();
        let built = temp.path().join("built");
        fake_build(&built);
        let staged = temp.path().join("motion-guide");
        stage(&built, &staged, "notices").unwrap();
        let mut names = Vec::new();
        for (folder, _) in ENGINES {
            for entry in fs::read_dir(staged.join(folder)).unwrap() {
                names.push(format!(
                    "{folder}/{}",
                    entry.unwrap().file_name().to_string_lossy()
                ));
            }
        }
        names.sort();
        assert_eq!(
            names,
            [
                "cpu/Guide.dll",
                "cpu/film.exe",
                "cpu/msvcp140.dll",
                "cpu/vcruntime140.dll",
                "cpu/vcruntime140_1.dll",
                "d3d11/Guide.dll",
                "d3d11/film.exe",
                "d3d11/msvcp140.dll",
                "d3d11/preview.hlsl",
                "d3d11/vcruntime140.dll",
                "d3d11/vcruntime140_1.dll",
            ],
            "no import library"
        );
        assert_eq!(
            fs::read_to_string(staged.join("NOTICES.txt")).unwrap(),
            "notices"
        );
    }

    #[test]
    fn a_build_without_the_runtime_fails() {
        let temp = tempfile::tempdir().unwrap();
        fake_build(temp.path());
        fs::remove_file(temp.path().join("cpu/vcruntime140_1.dll")).unwrap();
        let error = check(temp.path()).unwrap_err();
        assert!(error.to_string().contains("vcruntime140_1.dll"), "{error}");
    }

    #[test]
    fn tidy_keeps_only_what_ships() {
        let temp = tempfile::tempdir().unwrap();
        fake_build(temp.path());
        tidy(temp.path()).unwrap();
        assert!(!temp.path().join("cpu/Guide.lib").exists());
        assert!(temp.path().join("cpu/Guide.dll").exists());
    }

    #[test]
    fn the_notices_carry_the_engines_licence_and_the_runtime() {
        let text = notices(workspace()).unwrap();
        assert!(text.contains("MIT License"), "{text}");
        assert!(text.contains("cth9191/cpp-motion-guide"));
        assert!(text.contains("vcruntime140_1.dll"));
        assert!(!text.contains("\r\r\n"));
    }

    #[test]
    fn the_engine_is_vendored_unchanged() {
        // The engine as spike #606 copied it from the reference repository
        // (commit in its README), line endings aside: a changed byte means
        // it is no longer the engine "as it is".
        use sha2::{Digest as _, Sha256};
        let engine = workspace().join(SOURCE_DIR).join("engine");
        for (name, pin) in [
            (
                "LICENSE",
                "7c3e6822ce55eb65395a0fe448e4337781c228e4119ebca18a19df24694af238",
            ),
            (
                "api.hpp",
                "4f07eb41ffcb108908f8374cdfe64733ae5f9f940ccdb42441fbc6c394387758",
            ),
            (
                "compile.cmd",
                "9b76f8e67219c00b73a8648971bd9ff9d852bf860344dd8d4fc7e3032daf28e0",
            ),
            (
                "cpu.cpp",
                "eff7b3d053ddd4284967036787b4c73330048593dc2bfc3a176f4cc66555aa42",
            ),
            (
                "film.hpp",
                "039ae46f676bb8cd0c37371cf41f7b750fcc343371455448ca095c50e1daabae",
            ),
            (
                "preview.hlsl",
                "7b86df9f7c40af6c935fa323d90eb29cf8e837c2b1fbd85ec24d319e08a6d78f",
            ),
            (
                "renderer.cpp",
                "f462b70f9877589ef7b79b30975cad93bacb94d1ac67b35d030fe669b00e9fb7",
            ),
            (
                "scene.hpp",
                "8d931c3f844873506ba6d4cf4b0cef717430967ea29abd028c25ed1834120e4a",
            ),
        ] {
            let bytes: Vec<u8> = fs::read(engine.join(name))
                .unwrap()
                .into_iter()
                .filter(|b| *b != b'\r')
                .collect();
            let digest: String = Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(digest, pin, "{name}");
        }
    }
}
