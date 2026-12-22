//! The few calls of GitHub's REST API a release needs, behind a trait so
//! the order they are made in is tested without GitHub.

use std::path::Path;
use std::time::Duration;

use anyhow::Context as _;
use serde::Deserialize;
use serde::de::DeserializeOwned;

#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub id: u64,
    pub tag_name: String,
    pub draft: bool,
    pub prerelease: bool,
    pub author: Author,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Author {
    pub login: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub id: u64,
    pub name: String,
    pub state: String,
    pub size: u64,
    /// `sha256:<hex>`, computed by GitHub from what it stored.
    pub digest: Option<String>,
}

#[derive(Debug)]
pub enum ApiError {
    /// GitHub answered with this status and text.
    Status(u16, String),
    /// No answer, or one that could not be read: the call may have worked.
    Lost(String),
}

impl ApiError {
    /// Whether another attempt may work.
    pub fn is_passing(&self) -> bool {
        match self {
            ApiError::Status(status, _) => matches!(status, 408 | 429 | 500..=599),
            ApiError::Lost(_) => true,
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Status(status, text) => write!(f, "GitHub answered {status}: {text}"),
            ApiError::Lost(why) => write!(f, "no answer from GitHub: {why}"),
        }
    }
}

impl std::error::Error for ApiError {}

pub trait GitHub {
    /// Every release; drafts only show to a token that may write.
    fn releases(&self) -> Result<Vec<Release>, ApiError>;
    fn release(&self, id: u64) -> Result<Release, ApiError>;
    /// The tag of the release `releases/latest` answers with, which is the
    /// one the app's update reads.
    fn latest_tag(&self) -> Result<Option<String>, ApiError>;
    /// The commit `tag` is on, if it exists.
    fn tag_commit(&self, tag: &str) -> Result<Option<String>, ApiError>;
    /// The text of `path` at `reference`.
    fn file(&self, path: &str, reference: &str) -> Result<String, ApiError>;

    fn create_draft(
        &self,
        tag: &str,
        commit: Option<&str>,
        title: &str,
        notes: &str,
    ) -> Result<Release, ApiError>;
    fn delete_release(&self, id: u64) -> Result<(), ApiError>;
    fn upload(&self, release: u64, name: &str, path: &Path) -> Result<(), ApiError>;
    fn delete_asset(&self, id: u64) -> Result<(), ApiError>;
    /// Publishes the draft as the latest release; GitHub creates `tag` on
    /// `commit` with it.
    fn publish(&self, id: u64, tag: &str, commit: &str) -> Result<(), ApiError>;
}

/// GitHub itself, for the repository and token of a workflow's run.
pub struct Rest {
    agent: ureq::Agent,
    repository: String,
    token: String,
}

const API: &str = "https://api.github.com";
const UPLOADS: &str = "https://uploads.github.com";

/// How many times a read is tried.
const READS: u32 = 4;

impl Rest {
    pub fn from_env() -> anyhow::Result<Self> {
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .https_only(true)
            .timeout_connect(Some(Duration::from_secs(30)))
            .timeout_send_body(Some(Duration::from_secs(20 * 60)))
            .timeout_recv_response(Some(Duration::from_secs(120)))
            .timeout_recv_body(Some(Duration::from_secs(120)))
            .build()
            .new_agent();
        Ok(Self {
            agent,
            repository: std::env::var("GITHUB_REPOSITORY").context("GITHUB_REPOSITORY")?,
            token: std::env::var("GH_TOKEN").context("GH_TOKEN")?,
        })
    }

    fn url(&self, path: &str) -> String {
        format!("{API}/repos/{}/{path}", self.repository)
    }

    fn request(&self, method: &str, url: &str, accept: &str) -> ureq::http::request::Builder {
        ureq::http::Request::builder()
            .method(method)
            .uri(url)
            .header("accept", accept)
            .header("authorization", format!("Bearer {}", self.token))
            .header("user-agent", "bardo-xtask")
            .header("x-github-api-version", "2022-11-28")
    }

    fn send(
        &self,
        request: ureq::http::Request<impl ureq::AsSendBody>,
    ) -> Result<String, ApiError> {
        let lost = |error: ureq::Error| ApiError::Lost(error.to_string());
        let mut response = self.agent.run(request).map_err(lost)?;
        let status = response.status().as_u16();
        let text = response.body_mut().read_to_string();
        if (200..300).contains(&status) {
            text.map_err(lost)
        } else {
            Err(ApiError::Status(status, text.unwrap_or_default()))
        }
    }

    /// A read, tried again while its error may pass.
    fn get(&self, path: &str, accept: &str) -> Result<String, ApiError> {
        let mut attempt = 1;
        loop {
            let request = self
                .request("GET", &self.url(path), accept)
                .body(())
                .map_err(|error| ApiError::Lost(error.to_string()))?;
            match self.send(request) {
                Err(error) if attempt < READS && error.is_passing() => {
                    println!("::warning::GET {path}: {error}");
                    std::thread::sleep(Duration::from_secs(u64::from(attempt) * 5));
                    attempt += 1;
                }
                other => return other,
            }
        }
    }

    fn json<T: DeserializeOwned>(&self, path: &str) -> Result<T, ApiError> {
        parse(&self.get(path, "application/vnd.github+json")?)
    }

    fn write(
        &self,
        method: &str,
        path: &str,
        body: &serde_json::Value,
    ) -> Result<String, ApiError> {
        let request = self
            .request(method, &self.url(path), "application/vnd.github+json")
            .header("content-type", "application/json")
            .body(body.to_string())
            .map_err(|error| ApiError::Lost(error.to_string()))?;
        self.send(request)
    }

    fn delete(&self, path: &str) -> Result<(), ApiError> {
        let request = self
            .request("DELETE", &self.url(path), "application/vnd.github+json")
            .body(())
            .map_err(|error| ApiError::Lost(error.to_string()))?;
        self.send(request).map(drop)
    }
}

fn parse<T: DeserializeOwned>(text: &str) -> Result<T, ApiError> {
    serde_json::from_str(text)
        .map_err(|error| ApiError::Lost(format!("unexpected answer: {error}")))
}

fn found<T>(answer: Result<T, ApiError>) -> Result<Option<T>, ApiError> {
    match answer {
        Ok(value) => Ok(Some(value)),
        Err(ApiError::Status(404, _)) => Ok(None),
        Err(error) => Err(error),
    }
}

impl GitHub for Rest {
    fn releases(&self) -> Result<Vec<Release>, ApiError> {
        let mut all = Vec::new();
        for page in 1.. {
            let releases: Vec<Release> =
                self.json(&format!("releases?per_page=100&page={page}"))?;
            let last = releases.len() < 100;
            all.extend(releases);
            if last {
                break;
            }
        }
        Ok(all)
    }

    fn release(&self, id: u64) -> Result<Release, ApiError> {
        self.json(&format!("releases/{id}"))
    }

    fn latest_tag(&self) -> Result<Option<String>, ApiError> {
        Ok(found(self.json::<Release>("releases/latest"))?.map(|release| release.tag_name))
    }

    fn tag_commit(&self, tag: &str) -> Result<Option<String>, ApiError> {
        #[derive(Deserialize)]
        struct Tag {
            object: Object,
        }
        #[derive(Deserialize)]
        struct Object {
            sha: String,
            r#type: String,
        }
        let Some(tag) = found(self.json::<Tag>(&format!("git/ref/tags/{tag}")))? else {
            return Ok(None);
        };
        // An annotated tag points at itself first.
        if tag.object.r#type == "tag" {
            let annotated: Tag = self.json(&format!("git/tags/{}", tag.object.sha))?;
            return Ok(Some(annotated.object.sha));
        }
        Ok(Some(tag.object.sha))
    }

    fn file(&self, path: &str, reference: &str) -> Result<String, ApiError> {
        self.get(
            &format!("contents/{path}?ref={reference}"),
            "application/vnd.github.raw+json",
        )
    }

    fn create_draft(
        &self,
        tag: &str,
        commit: Option<&str>,
        title: &str,
        notes: &str,
    ) -> Result<Release, ApiError> {
        let mut body = serde_json::json!({
            "tag_name": tag, "name": title, "body": notes, "draft": true,
        });
        if let Some(commit) = commit {
            body["target_commitish"] = commit.into();
        }
        parse(&self.write("POST", "releases", &body)?)
    }

    fn delete_release(&self, id: u64) -> Result<(), ApiError> {
        self.delete(&format!("releases/{id}"))
    }

    fn upload(&self, release: u64, name: &str, path: &Path) -> Result<(), ApiError> {
        let lost = |error: String| ApiError::Lost(error);
        let file = std::fs::File::open(path).map_err(|error| lost(error.to_string()))?;
        let size = file
            .metadata()
            .map_err(|error| lost(error.to_string()))?
            .len();
        let url = format!(
            "{UPLOADS}/repos/{}/releases/{release}/assets?name={name}",
            self.repository
        );
        let request = self
            .request("POST", &url, "application/vnd.github+json")
            .header("content-type", "application/octet-stream")
            .header("content-length", size)
            .body(file)
            .map_err(|error| lost(error.to_string()))?;
        self.send(request).map(drop)
    }

    fn delete_asset(&self, id: u64) -> Result<(), ApiError> {
        self.delete(&format!("releases/assets/{id}"))
    }

    fn publish(&self, id: u64, tag: &str, commit: &str) -> Result<(), ApiError> {
        let body = serde_json::json!({
            "tag_name": tag, "target_commitish": commit,
            "draft": false, "prerelease": false, "make_latest": "true",
        });
        self.write("PATCH", &format!("releases/{id}"), &body)
            .map(drop)
    }
}
