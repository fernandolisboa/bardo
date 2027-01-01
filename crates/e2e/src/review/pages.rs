//! The guide page of each place the checks name: what the user was promised
//! there, for the reviewers.

/// By the place's name in the catalog, its first piece that has a page.
/// `None` for what no page is about.
const PAGES: [(&str, Option<&str>); 73] = [
    ("Accounts", Some("network-accounts")),
    ("Ask Bardo", Some("ask-bardo")),
    ("Brief", Some("brief")),
    ("Capture", Some("capture")),
    ("Captures", Some("capture")),
    ("Channels", Some("channels")),
    ("Channels and accounts", Some("channels")),
    ("Clips", Some("clips")),
    ("Costs", Some("costs")),
    ("Dossier", Some("dossier")),
    ("Edit", Some("editor")),
    ("Editor", Some("editor")),
    ("Entries", Some("dossier")),
    ("Every place", Some("what-bardo-is")),
    ("Every stage of a video", Some("projects")),
    ("Export folder", Some("exporting")),
    ("Global library", Some("global-library")),
    ("Guide", Some("what-bardo-is")),
    ("Highlight", Some("highlight")),
    ("Highlights", Some("highlights")),
    ("Ideas", Some("themes-ranking")),
    ("Installer", Some("install")),
    ("Jobs", Some("jobs")),
    ("Media", Some("dossier")),
    ("Music", Some("script")),
    ("Narration", Some("narration")),
    ("Narrators", Some("personas")),
    ("Navigation", Some("what-bardo-is")),
    ("Outside Bardo", None),
    ("Overview", Some("overview")),
    ("Performance", Some("performance-metrics")),
    ("Production", Some("projects")),
    ("Products", Some("products")),
    ("Project switcher", Some("your-projects")),
    ("Projects", Some("your-projects")),
    ("Prompt templates", Some("templates")),
    ("Publish", Some("uploading")),
    ("Render", Some("render")),
    ("Render review", Some("render")),
    ("Research", Some("niche-research")),
    ("Run ahead", Some("run-ahead")),
    ("Scenes", Some("scenes")),
    ("Script", Some("script")),
    ("Search", Some("shortcuts")),
    ("Settings", Some("settings")),
    ("Settings › 3D scenes", Some("3d-scene-settings")),
    ("Settings › About", Some("about")),
    ("Settings › Appearance", Some("settings")),
    ("Settings › Backup", Some("backup")),
    ("Settings › Checks", Some("checks-settings")),
    ("Settings › Custom scenes", Some("custom-scene-settings")),
    ("Settings › Dossier", Some("dossier-settings")),
    ("Settings › Keys", Some("api-keys")),
    ("Settings › Keys and plans", Some("api-keys")),
    ("Settings › Language and help", Some("language-and-help")),
    ("Settings › Media banks", Some("media-banks")),
    ("Settings › Metrics", Some("metrics-sync")),
    ("Settings › Motion guides", Some("motion-guide-settings")),
    ("Settings › Networks", Some("app-credentials")),
    ("Settings › Publishing", Some("background-agent")),
    ("Settings › Storage", Some("storage")),
    ("Settings › This project", Some("project-keys")),
    ("Settings › Who does the work", Some("ai-providers")),
    ("Appearance", Some("settings")),
    ("Setup", Some("api-keys")),
    ("Styles", Some("styles")),
    ("Templates", Some("templates")),
    ("Title bar", Some("what-bardo-is")),
    ("Unseen list", Some("run-ahead")),
    ("Video settings", Some("projects")),
    ("Videos", Some("projects")),
    ("Welcome", Some("first-video")),
    ("World", Some("world")),
];

/// The pages of `place` (`Scenes, Clips › Draft`), the first of them the one
/// the check is about; an error for a place no one gave a page.
pub fn of(place: &str) -> Result<Vec<&'static str>, String> {
    let mut found = Vec::new();
    for piece in place.split(',').map(str::trim) {
        let known = PAGES
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(piece))
            .or_else(|| {
                let whole = piece.split(" › ").next()?;
                PAGES.iter().find(|(name, _)| *name == whole)
            });
        let (_, page) = known.ok_or_else(|| format!("no guide page is given for {piece:?}"))?;
        found.extend(page.filter(|page| !found.contains(page)));
    }
    Ok(found)
}
