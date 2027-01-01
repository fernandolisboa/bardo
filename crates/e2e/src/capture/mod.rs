//! `capture`: the run that pays real providers once for each answer the QA
//! needs (#540, `docs/spec/ai-qa.md` *The capture run*), and its rehearsal,
//! which goes the same way with stand-in answers and no key.
//!
//! - `plan`: what a run would do and the most it may cost.
//! - `prices`: the rates to hold against each provider's page before it.
//! - `rehearse`: everything, answered by the repository's cassettes.
//! - `run`: the real one. Its keys come on standard input, so that no
//!   program it starts is given them.
//! - `gate`: searches what a run made for the same keys. Nothing is
//!   uploaded unless it passes.
//! - `merge`: puts a gated run's cassettes in the repository.
//!
//! What it prints has no key and nothing a provider said: the log of a
//! public repository is public.

mod author;
mod calls;
mod gate;
mod golden;
mod money;
mod plan;
mod record;
#[allow(clippy::module_inception)]
mod run;
mod stand;
mod studio;
#[cfg(test)]
mod tests;
mod writer;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context as _, bail, ensure};
use bardo_domain::{ApiKey, Provider, ProviderFailureKind};
use bardo_replay::{Came, Capture, Exchange, FOLDER_VARIABLE, Library, NETWORK, Origin};
use serde_json::{Value, json};

use plan::{Chosen, Earlier, Plan, Step, Wanted};
use run::{Refused, Run};

const USAGE: &str = "usage: bardo-e2e capture <plan | prices | rehearse | run | gate | merge> \
     [--out <folder>] [--only <step>,...] [--again <step>,...] [--ceiling <usd>] \
     [--earlier <folder of ledgers>] [--made <folder of an earlier run's made files>] \
     [--interview <file>] [--prices-read <YYYY-MM-DD>] [--minutes <n>] [--name <run>]";

/// The names the keys have (`docs/spec/ai-qa.md`), and whether a run needs
/// them. Higgsfield's has two parts.
const KEYS: [(&str, Provider); 8] = [
    ("QA_ANTHROPIC_API_KEY", Provider::Claude),
    ("QA_OPENAI_API_KEY", Provider::OpenAi),
    ("QA_GEMINI_API_KEY", Provider::Gemini),
    ("QA_ELEVENLABS_API_KEY", Provider::ElevenLabs),
    ("QA_KLING_API_KEY", Provider::Kling),
    ("QA_TYPESAFE_API_KEY", Provider::TypeSafe),
    ("QA_YOUTUBE_API_KEY", Provider::YouTubeData),
    ("QA_HIGGSFIELD_KEY_ID", Provider::Higgsfield),
];
const HIGGSFIELD_SECRET: &str = "QA_HIGGSFIELD_KEY_SECRET";
/// Bardo's banks answer without them; their answers stay written.
const OPTIONAL: [&str; 2] = ["QA_PEXELS_API_KEY", "QA_PIXABAY_API_KEY"];

/// The hosts Bardo asks: any other a request goes to is a store.
const APIS: [&str; 8] = [
    "api.anthropic.com",
    "api.openai.com",
    "generativelanguage.googleapis.com",
    "api.elevenlabs.io",
    "api.higgsfield.ai",
    "api-singapore.klingai.com",
    "api.typesafe.ai",
    "www.googleapis.com",
];

pub fn is_api(host: &str) -> bool {
    APIS.contains(&host)
}

type Driver = fn(&Run) -> anyhow::Result<()>;

const DRIVERS: &[(&str, Driver)] = &[
    ("key-checks", calls::key_checks),
    ("free-data", calls::free_data),
    ("voices", calls::voices),
    ("banks", calls::banks),
    ("claude-text", calls::claude_text),
    ("openai-text", calls::openai_text),
    ("gemini-text", calls::gemini_text),
    ("claude-research", calls::claude_research),
    ("openai-research", calls::openai_research),
    ("jev", calls::jev),
    ("gemini-pictures", calls::gemini_pictures),
    ("openai-pictures", calls::openai_pictures),
    ("gemini-video", calls::gemini_video),
    ("openai-video", calls::openai_video),
    ("gemini-sound", calls::gemini_sound),
    ("eleven-sound", calls::eleven_sound),
    ("eleven-change", calls::eleven_change),
    ("eleven-dub", calls::eleven_dub),
    ("eleven-v4", calls::eleven_v4),
    ("higgsfield-clip", calls::higgsfield_clip),
    ("higgsfield-cancelled", calls::higgsfield_cancelled),
    ("higgsfield-take", calls::higgsfield_take),
    ("higgsfield-guided", calls::higgsfield_guided),
    ("higgsfield-references", calls::higgsfield_references),
    ("higgsfield-kling4", calls::higgsfield_kling4),
    ("kling-clip", calls::kling_clip),
    ("kling-references", calls::kling_references),
    ("kling-take", calls::kling_take),
    ("kling-4", calls::kling_4),
    ("omni-clip", calls::omni_clip),
    ("omni-edits", calls::omni_edits),
    ("golden-video", studio::golden_video),
    ("long-video", studio::long_video),
    ("plans", studio::plans),
    ("characters", studio::characters),
    ("pose-models", studio::pose_models),
    ("google-voice", studio::google_voice),
    ("ad", studio::ad),
    ("ad-of-an-idea", studio::ad_of_an_idea),
    ("ad-orders", studio::ad_orders),
    ("golden-highlights", studio::golden_highlights),
    ("highlights-elsewhere", studio::highlights_elsewhere),
    ("highlights-orders", studio::highlights_orders),
];

fn driver(step: &Step) -> anyhow::Result<Driver> {
    DRIVERS
        .iter()
        .find(|(name, _)| *name == step.run)
        .map(|(_, driver)| *driver)
        .with_context(|| format!("{}: nothing makes `{}`", step.id, step.run))
}

#[derive(Debug, Clone, Default)]
struct Asked {
    out: PathBuf,
    wanted: Wanted,
    earlier: Option<PathBuf>,
    made: Option<PathBuf>,
    interview: Option<PathBuf>,
    prices_read: Option<String>,
    minutes: Option<u64>,
    name: String,
}

impl Asked {
    fn read(args: &[String]) -> anyhow::Result<Self> {
        let mut asked = Self {
            out: "target/capture".into(),
            name: "local".into(),
            ..Self::default()
        };
        let list = |value: &str| -> Vec<String> {
            value
                .split([',', ' '])
                .filter(|one| !one.is_empty())
                .map(str::to_owned)
                .collect()
        };
        let mut args = args.iter();
        while let Some(name) = args.next() {
            let value = args.next().with_context(|| format!("{name}: {USAGE}"))?;
            // A workflow's empty field is a field left out.
            if value.is_empty() {
                continue;
            }
            match name.as_str() {
                "--out" => asked.out = value.into(),
                "--only" => asked.wanted.only = list(value),
                "--again" => asked.wanted.again = list(value),
                "--ceiling" => {
                    asked.wanted.ceiling_usd = Some(
                        value
                            .parse()
                            .with_context(|| format!("--ceiling {value}"))?,
                    );
                }
                "--earlier" => asked.earlier = Some(value.into()),
                "--made" => asked.made = Some(value.into()),
                "--interview" => asked.interview = Some(value.into()),
                "--prices-read" => asked.prices_read = Some(value.clone()),
                "--minutes" => asked.minutes = Some(value.parse()?),
                "--name" => asked.name = value.clone(),
                _ => bail!("{name}: {USAGE}"),
            }
        }
        Ok(asked)
    }
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let Some((command, rest)) = args.split_first() else {
        bail!("{USAGE}");
    };
    let root = Path::new(".");
    if command == "merge" {
        let [from] = rest else {
            bail!("usage: bardo-e2e capture merge <the run's cassettes folder>");
        };
        for id in record::merge(Path::new(from), root)? {
            println!("{id}");
        }
        return Ok(());
    }
    let asked = Asked::read(rest)?;
    match command.as_str() {
        "plan" => {
            println!("{}", said(&choose(root, &asked)?));
            println!("{}", never_done(&Plan::read(root)?));
            Ok(())
        }
        "prices" => prices(root),
        "rehearse" => perform(root, &asked, true),
        "run" => perform(root, &asked, false),
        "gate" => search(root, &asked),
        _ => bail!("{USAGE}"),
    }
}

fn choose(root: &Path, asked: &Asked) -> anyhow::Result<Chosen> {
    let plan = Plan::read(root)?;
    let earlier = match &asked.earlier {
        Some(folder) => Earlier::read(folder)?,
        None => Earlier::default(),
    };
    let captured: BTreeSet<String> = Library::read(root)?
        .cassettes
        .cassette
        .into_iter()
        .filter(|one| one.origin == Origin::Captured)
        .map(|one| one.id)
        .collect();
    plan.choose(&asked.wanted, &earlier, &captured)
}

fn said(chosen: &Chosen) -> String {
    let mut out =
        String::from("| Step | Account | At most (US$) | What |\n| --- | --- | ---: | --- |\n");
    for step in &chosen.steps {
        out.push_str(&format!(
            "| {} | {} | {:.2} | {} |\n",
            step.id, step.account, step.most_usd, step.what
        ));
    }
    let mut by_account: BTreeMap<&str, f64> = BTreeMap::new();
    for step in &chosen.steps {
        *by_account.entry(&step.account).or_default() += step.most_usd;
    }
    out.push_str("\nAt most, by account: ");
    let each: Vec<String> = by_account
        .iter()
        .filter(|(_, usd)| **usd > 0.0)
        .map(|(account, usd)| format!("{account} US$ {usd:.2}"))
        .collect();
    out.push_str(&each.join(", "));
    out.push_str(&format!(
        "\n\nThis run may cost up to US$ {:.2}. Earlier runs may have cost US$ {:.2}. The ceiling \
         is US$ {:.2}.\n",
        chosen.most_usd, chosen.booked_usd, chosen.ceiling_usd
    ));
    for (id, why) in &chosen.skipped {
        out.push_str(&format!("\n- Left out: {id} ({why})"));
    }
    out
}

/// What no step does, and why.
fn never_done(plan: &Plan) -> String {
    let mut out = String::from("\nNo step does these:\n");
    for one in &plan.left_out {
        let all: Vec<&str> = one
            .covers
            .iter()
            .chain(&one.checks)
            .map(String::as_str)
            .collect();
        out.push_str(&format!("\n- {}: {}", all.join(", "), one.why));
    }
    out
}

fn prices(root: &Path) -> anyhow::Result<()> {
    let plan = Plan::read(root)?;
    println!("Hold these against each provider's own page before a run:\n");
    for page in &plan.price_page {
        println!("- {}: {}", page.account, page.page);
    }
    println!("\nThe rates Bardo prices with are in crates/app/data/rates.toml.");
    Ok(())
}

/// The keys as the workflow hands them over: `NAME=value` lines on standard
/// input.
fn secrets_from_input() -> anyhow::Result<BTreeMap<String, String>> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .context("reading the keys")?;
    Ok(text
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
        .filter(|(_, value)| !value.is_empty())
        .collect())
}

/// Keys nobody was given, in each provider's shape.
fn stand_in_secrets() -> BTreeMap<String, String> {
    let mut all: BTreeMap<String, String> = KEYS
        .iter()
        .map(|(name, provider)| {
            (
                (*name).to_owned(),
                format!("rehearsal-{}-0001-abcdefghij", provider.code()),
            )
        })
        .collect();
    all.insert(
        HIGGSFIELD_SECRET.into(),
        "rehearsal-secret-0002-klmnop".into(),
    );
    all
}

/// Every key a run needs, or which are missing. Never a value.
fn keys(secrets: &BTreeMap<String, String>) -> anyhow::Result<BTreeMap<&'static str, ApiKey>> {
    let mut missing: Vec<&str> = KEYS
        .iter()
        .map(|(name, _)| *name)
        .chain([HIGGSFIELD_SECRET])
        .filter(|name| !secrets.contains_key(*name))
        .collect();
    missing.sort_unstable();
    ensure!(
        missing.is_empty(),
        "nothing was asked: {} missing in the environment qa-capture",
        missing.join(", ")
    );
    for name in secrets.keys() {
        let known = KEYS.iter().any(|(known, _)| known == name)
            || name == HIGGSFIELD_SECRET
            || OPTIONAL.contains(&name.as_str());
        ensure!(known, "{name} is no key of the capture run");
    }
    let mut keys = BTreeMap::new();
    for (name, provider) in KEYS {
        let mut value = secrets[name].clone();
        if provider == Provider::Higgsfield {
            value = format!("{value}:{}", secrets[HIGGSFIELD_SECRET]);
        }
        let key = ApiKey::parse(provider, &value)
            .map_err(|error| anyhow::anyhow!("{name} is not a key: {error:?}"))?;
        keys.insert(provider.code(), key);
    }
    Ok(keys)
}

/// What the gate looks for: each secret, and the two parts of Higgsfield's
/// together.
fn searched(secrets: &BTreeMap<String, String>) -> Vec<String> {
    let mut all: Vec<String> = secrets.values().cloned().collect();
    if let (Some(id), Some(secret)) = (
        secrets.get("QA_HIGGSFIELD_KEY_ID"),
        secrets.get(HIGGSFIELD_SECRET),
    ) {
        all.push(format!("{id}:{secret}"));
    }
    all
}

fn today() -> jiff::civil::Date {
    jiff::Timestamp::now()
        .to_zoned(jiff::tz::TimeZone::UTC)
        .date()
}

/// Prices change: a run refuses a reading more than two days old.
fn check_prices_read(read: Option<&str>) -> anyhow::Result<()> {
    let read = read.context(
        "nothing was asked: read each provider's price page first (`capture prices`), and say the \
         day in --prices-read",
    )?;
    let read: jiff::civil::Date = read
        .parse()
        .ok()
        .with_context(|| format!("{read} is not a day (YYYY-MM-DD)"))?;
    let days = (today() - read).get_days();
    ensure!(
        (-1..=2).contains(&days),
        "nothing was asked: the prices were read on {read}, more than two days ago"
    );
    Ok(())
}

fn ffmpeg() -> anyhow::Result<PathBuf> {
    Ok(bardo_media::ffmpeg::Ffmpeg::locate()
        .map_err(|error| anyhow::anyhow!("the bundled ffmpeg: {error:?}"))?
        .ffmpeg_path()
        .to_path_buf())
}

fn perform(root: &Path, asked: &Asked, rehearsal: bool) -> anyhow::Result<()> {
    run::REHEARSAL.store(rehearsal, std::sync::atomic::Ordering::Relaxed);
    if !rehearsal {
        // A panic's words may quote an answer, and the log is public.
        std::panic::set_hook(Box::new(|_| eprintln!("something broke down")));
    }
    let chosen = choose(root, asked)?;
    for step in &chosen.steps {
        driver(step)?;
    }
    if !rehearsal {
        check_prices_read(asked.prices_read.as_deref())?;
        // The recorder is in this program: only the variable lets it reach
        // the network.
        ensure!(
            std::env::var_os(FOLDER_VARIABLE).is_some_and(|value| value == NETWORK),
            "nothing was asked: {FOLDER_VARIABLE} is not `{NETWORK}`"
        );
        for (name, _) in KEYS {
            ensure!(
                std::env::var_os(name).is_none(),
                "nothing was asked: {name} is in this program's environment, where every program \
                 it starts would find it"
            );
        }
        let brief = golden::Highlights::read(root)?;
        let file = asked.interview.as_ref().context(
            "nothing was asked: bring the interview of e2e/qa/golden-highlights.toml in \
             --interview",
        )?;
        brief.check(file)?;
    }
    let secrets = if rehearsal {
        stand_in_secrets()
    } else {
        secrets_from_input()?
    };
    let keys = keys(&secrets)?;
    ensure!(
        !asked.out.exists() || std::fs::read_dir(&asked.out)?.next().is_none(),
        "{} is not empty",
        asked.out.display()
    );
    std::fs::create_dir_all(asked.out.join("result"))?;
    std::fs::create_dir_all(asked.out.join("ledger"))?;
    println!("{}\n", said(&chosen));

    let theatre = rehearsal
        .then(|| -> anyhow::Result<_> {
            let mut library = Library::read(root)?;
            let own = bardo_replay::Cassettes::read(&root.join("e2e/qa/rehearsal.toml"))?;
            library.cassettes.cassette.extend(own.cassette);
            Ok(stand::Theatre::new(library, asked.out.join("work")))
        })
        .transpose()?;
    let capture = bardo_replay::install(Capture::new(
        Plan::read(root)?.free,
        &asked
            .out
            .join("ledger")
            .join(format!("{}.jsonl", asked.name)),
        theatre
            .clone()
            .map(|theatre| Box::new(theatre) as Box<dyn bardo_replay::Stand>),
    )?)?;
    let run = Run {
        root: root.to_owned(),
        out: asked.out.join("result"),
        work: asked.out.join("work"),
        earlier: asked.made.clone(),
        source: asked.interview.clone(),
        capture,
        rehearsal,
        ffmpeg: ffmpeg()?,
        keys,
        name: format!("qa-{}", asked.name),
        rates: money::Rates::read(root)?,
        step: None.into(),
        takes: Vec::new().into(),
        billed: Vec::new().into(),
        notes: Vec::new().into(),
        deadline: None.into(),
    };
    let secrets = gate::Secrets::new(root, &searched(&secrets))?;
    let minutes = asked.minutes.unwrap_or(5 * 60);
    let mut show = Show {
        run: &run,
        theatre,
        secrets: &secrets,
        placeholders: gate::placeholders(root)?,
        library: Library::read(root)?,
        until: Instant::now() + Duration::from_secs(minutes * 60),
        day: today().to_string(),
        steps: Vec::new(),
        captured: Vec::new(),
        drafts: Vec::new(),
        findings: Vec::new(),
        booked_usd: chosen.booked_usd,
        last_refusal: None,
    };
    watch(capture, minutes);
    let whole = show.perform(&chosen);
    show.save(&chosen)?;
    let failed = show
        .steps
        .iter()
        .filter(|step| step["ended"] != "done")
        .count();
    println!(
        "\n{} of {} steps done. This run may have cost up to US$ {:.2}.",
        show.steps.len() - failed,
        chosen.steps.len(),
        show.booked_usd - chosen.booked_usd
    );
    whole?;
    ensure!(failed == 0, "{failed} step(s) did not end well");
    Ok(())
}

/// Ends a run that no longer ends itself: a request that hangs must not
/// keep the gate and the upload waiting. What is paid for is in the ledger,
/// and what is done was saved after its step.
fn watch(capture: &'static Capture, minutes: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(minutes * 60));
        capture.stop("its time is up");
        std::thread::sleep(Duration::from_secs(20 * 60));
        eprintln!("the run did not end in time and was ended");
        std::process::exit(3);
    });
}

/// A run under way.
struct Show<'a> {
    run: &'a Run,
    theatre: Option<stand::Theatre>,
    secrets: &'a gate::Secrets,
    placeholders: Vec<gate::Placeholder>,
    library: Library,
    until: Instant,
    day: String,
    steps: Vec<Value>,
    captured: Vec<bardo_replay::Cassette>,
    drafts: Vec<bardo_replay::Cassette>,
    findings: Vec<record::Finding>,
    booked_usd: f64,
    last_refusal: Option<Refusal>,
}

/// The last paid request of a step that was refused.
struct Refusal {
    host: String,
    status: u16,
    no_credit: bool,
}

/// Whether a refusal is about money: providers say it with a 429 too.
fn no_credit(status: u16, body: &[u8]) -> bool {
    // Kling: no package, none left, one that ended.
    let code = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|body| body["code"].as_u64());
    let text = String::from_utf8_lossy(body).to_ascii_lowercase();
    status == 402
        || matches!(code, Some(1100..=1102))
        || ["insufficient_quota", "quota_exceeded", "credit"]
            .iter()
            .any(|word| text.contains(word))
}

fn minutes(step: &Step) -> Duration {
    Duration::from_secs(step.minutes.unwrap_or(20) * 60)
}

/// Why no step may ask the refusing host again, if so.
fn closes(
    kind: Option<ProviderFailureKind>,
    refusal: &Refusal,
    was_busy: bool,
) -> Option<&'static str> {
    if kind == Some(ProviderFailureKind::Rejected) || refusal.status == 401 {
        return Some("the account refused its key");
    }
    let limited = kind == Some(ProviderFailureKind::LimitReached) && refusal.status != 429;
    if refusal.no_credit || limited {
        return Some("the account is at its limit");
    }
    (refusal.status == 429 && was_busy).then_some("it was asked too often, two steps in a row")
}

impl Show<'_> {
    fn perform(&mut self, chosen: &Chosen) -> anyhow::Result<()> {
        // An account that refuses its key or has no credit is not asked
        // again.
        let mut closed: BTreeMap<String, &'static str> = BTreeMap::new();
        // One that was asked too often may answer the next step.
        let mut busy: BTreeSet<String> = BTreeSet::new();
        for step in &chosen.steps {
            if let Some(why) = self.run.capture.stopped() {
                self.left(step, &format!("the run has stopped: {why}"));
                continue;
            }
            if let Some((host, why)) = closed.iter().find(|(host, _)| step.asks(host)) {
                self.left(step, &format!("{host}: {why}"));
                continue;
            }
            // A step cut off half-way is paid for whole.
            if Instant::now() + minutes(step) > self.until {
                self.left(step, "it may take longer than the run has left");
                continue;
            }
            let ended = self.step(step)?;
            if step.id == "key-checks" && ended.is_err() {
                self.run
                    .capture
                    .stop("a key is not accepted: nothing was paid for");
            }
            if let Err(error) = &ended {
                let kind = error.downcast_ref::<Refused>().map(|refused| refused.0);
                if let Some(refusal) = self.last_refusal.take() {
                    let again = busy.contains(&refusal.host);
                    if let Some(why) = closes(kind, &refusal, again) {
                        closed.insert(refusal.host, why);
                    } else if refusal.status == 429 {
                        busy.insert(refusal.host);
                    }
                }
            } else {
                busy.retain(|host| !step.asks(host));
            }
            self.save(chosen)?;
        }
        Ok(())
    }

    fn left(&mut self, step: &Step, why: &str) {
        println!("{}: left out ({why})", step.id);
        self.steps
            .push(json!({ "step": step.id, "ended": "left out", "why": why }));
    }

    /// One step. An `Err` outside is the machine's own: the run ends.
    fn step(&mut self, step: &Step) -> anyhow::Result<anyhow::Result<()>> {
        let run = self.run;
        if let Some(theatre) = &self.theatre {
            theatre.set(step)?;
        }
        *run.step.borrow_mut() = Some(step.clone());
        run.takes.borrow_mut().clear();
        let billed_before = run.billed.borrow().len();
        *run.deadline.borrow_mut() = Some((Instant::now() + minutes(step)).min(self.until));
        run.capture.begin(&step.id, &step.paid);
        let refused_before = run.capture.refused().len();
        let make = driver(step)?;
        let mut ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make(run)))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("it broke down")));
        let paid = run.capture.paid_so_far();
        let exchanges = run.capture.end();
        let refused = run.capture.refused().split_off(refused_before);
        self.last_refusal = exchanges.iter().rev().find_map(|one| match &one.came {
            Came::Answer { answer, .. } if one.paid && answer.status >= 400 => Some(Refusal {
                host: one.host.clone(),
                status: answer.status,
                no_credit: no_credit(answer.status, &answer.body),
            }),
            _ => None,
        });
        if ended.is_ok() && !refused.is_empty() {
            ended = Err(anyhow::anyhow!(
                "{} request(s) the plan did not allow",
                refused.len()
            ));
        }
        // Whole, whatever it seems to have cost.
        if paid > 0 {
            self.booked_usd += step.most_usd;
        }
        let priced: f64 = run.billed.borrow()[billed_before..]
            .iter()
            .filter_map(|one| one.usd)
            .sum::<f64>()
            + 0.0;
        if priced > step.most_usd + 1e-6 {
            run.capture.stop(&format!(
                "{} cost about US$ {priced:.2}, more than its US$ {:.2}",
                step.id, step.most_usd
            ));
        }
        if let Err(error) = self.keep(step, &exchanges) {
            // The answers are paid for: say so, and go on with the rest.
            run.note(&format!("its answers were not recorded: {error:#}"));
            ended = ended.and(Err(error));
        }
        let why = ended.as_ref().err().map(|error| format!("{error:#}"));
        println!(
            "{}: {} ({paid} paid request(s), about US$ {priced:.2}){}",
            step.id,
            if why.is_none() { "done" } else { "failed" },
            why.as_ref()
                .map(|why| format!(": {why}"))
                .unwrap_or_default()
        );
        for one in &refused {
            println!("  refused: {}", self.address_alone(one));
        }
        self.steps.push(json!({
            "step": step.id,
            "account": step.account,
            "checks": step.checks,
            "covers": step.covers,
            "ended": if why.is_none() { "done" } else { "failed" },
            "why": why,
            "paid_requests": paid,
            "priced_usd": priced,
            "booked_usd": if paid > 0 { step.most_usd } else { 0.0 },
            "refused": refused,
        }));
        *run.step.borrow_mut() = None;
        Ok(ended)
    }

    /// A refusal without what a made-up name in its path could give away.
    fn address_alone(&self, refused: &str) -> String {
        self.secrets.blank(refused)
    }

    /// Writes down what a step's requests were answered.
    fn keep(&mut self, step: &Step, exchanges: &[Exchange]) -> anyhow::Result<()> {
        let run = self.run;
        let takes = run.takes.borrow();
        let mut scrubber = record::Scrubber::new(self.secrets, &self.placeholders);
        scrubber.learn_all(exchanges);
        // First: what the step wrote down may name what its answers did,
        // and until it is cleaned it is not in the result.
        let raw = run.raw_evidence(&step.id);
        if raw.exists() {
            for file in gate::files(&raw)? {
                let mut bytes = std::fs::read(&file)?;
                if let Ok(text) = std::str::from_utf8(&bytes) {
                    bytes = scrubber.clean(text).into_bytes();
                }
                let name = file.strip_prefix(&raw)?.to_string_lossy().into_owned();
                run.keep_result(&format!("evidence/{}/{name}", step.id), &bytes)?;
            }
            std::fs::remove_dir_all(&raw)?;
        }
        let recorded = record::record(
            exchanges,
            &takes,
            &self.library,
            &run.root,
            &mut scrubber,
            &self.day,
        )?;
        let drafted = record::drafts(&step.id, exchanges, &takes, &mut scrubber, &self.day);
        let folder = run.out.join("cassettes");
        for (name, bytes) in recorded.files.iter().chain(&drafted.files) {
            let file = folder.join(name);
            std::fs::create_dir_all(file.parent().context("a folder")?)?;
            std::fs::write(file, bytes)?;
        }
        for one in recorded.cassettes.cassette {
            self.captured.retain(|kept| kept.id != one.id);
            self.captured.push(one);
        }
        self.drafts.extend(drafted.cassettes.cassette);
        self.findings.extend(recorded.findings);
        // What was asked, with its keys cut, for whoever finishes a draft.
        let mut log = String::new();
        for exchange in exchanges {
            let mut asked = serde_json::to_value(&exchange.asked)?;
            // What a player did with it: nothing was played here.
            if let Some(asked) = asked.as_object_mut() {
                asked.remove("outcome");
            }
            cut_whole(&mut asked);
            log.push_str(&scrubber.clean(&asked.to_string()));
            log.push('\n');
        }
        run.keep_result(
            &format!("evidence/{}/requests.jsonl", step.id),
            log.as_bytes(),
        )
    }

    /// Everything known so far, in files: a run cut off keeps what it has.
    fn save(&self, chosen: &Chosen) -> anyhow::Result<()> {
        let run = self.run;
        let out = &run.out;
        let cassettes = out.join("cassettes");
        std::fs::create_dir_all(&cassettes)?;
        for (name, all) in [
            ("captured.toml", &self.captured),
            ("drafts.toml", &self.drafts),
        ] {
            let all = bardo_replay::Cassettes {
                cassette: all.clone(),
            };
            std::fs::write(cassettes.join(name), toml::to_string(&all)?)?;
        }
        std::fs::write(
            out.join("billed.md"),
            money::table(&run.billed.borrow(), &self.day),
        )?;
        let contract = out.join("contract");
        let mut by_cassette: BTreeMap<&str, Vec<&record::Finding>> = BTreeMap::new();
        for one in &self.findings {
            by_cassette.entry(&one.cassette).or_default().push(one);
        }
        for (id, findings) in by_cassette {
            std::fs::create_dir_all(&contract)?;
            let mut text = format!(
                "The capture run of {} got an answer whose shape differs from the one written \
                 from the provider's page, in cassette `{id}`:\n\n",
                self.day
            );
            for one in findings {
                text.push_str(&format!("- answer {}: {}\n", one.step, one.what));
            }
            text.push_str(
                "\nCheck whether the adapter reads the field, then correct the written fixture \
                 or the adapter.\n",
            );
            std::fs::write(contract.join(format!("{id}.md")), self.secrets.blank(&text))?;
        }
        let summary = json!({
            "day": self.day,
            "rehearsal": run.rehearsal,
            "steps": self.steps,
            "left_out": chosen.skipped,
            "stopped": run.capture.stopped(),
            "booked_usd": self.booked_usd - chosen.booked_usd,
            "booked_by_earlier_runs_usd": chosen.booked_usd,
            "ceiling_usd": chosen.ceiling_usd,
            "billed": *run.billed.borrow(),
            "notes": *run.notes.borrow(),
        });
        std::fs::write(
            out.join("run.json"),
            self.secrets.blank(&serde_json::to_string_pretty(&summary)?),
        )?;
        Ok(())
    }
}

/// The log keeps the last characters of a key; a public file keeps none.
fn cut_whole(value: &mut Value) {
    match value {
        Value::String(text) if text.starts_with('…') => *text = "…".into(),
        Value::Array(all) => all.iter_mut().for_each(cut_whole),
        Value::Object(fields) => fields.values_mut().for_each(cut_whole),
        _ => {}
    }
}

/// Searches a run's folder. One of the run's own keys ends the job and
/// nothing leaves. A file with only the shape of a key, or one that cannot
/// be searched, is set aside in `held` and the rest, which is paid for, may
/// leave.
fn search(root: &Path, asked: &Asked) -> anyhow::Result<()> {
    let given = secrets_from_input()?;
    // A gate that looks for nothing passes everything.
    keys(&given).context("the gate needs the keys the run had")?;
    let secrets = gate::Secrets::new(root, &searched(&given))?;
    let mut searched = 0;
    let mut hits = Vec::new();
    for part in ["result", "ledger"] {
        let folder = asked.out.join(part);
        if folder.exists() {
            searched += gate::files(&folder)?.len();
            let found = secrets.search(&folder)?;
            hits.extend(
                found
                    .into_iter()
                    .map(|(name, what)| (Path::new(part).join(name), what)),
            );
        }
    }
    ensure!(searched > 0, "nothing to search in {}", asked.out.display());
    for (file, what) in &hits {
        println!("{}: {what}", secrets.blank(&file.display().to_string()));
    }
    ensure!(
        hits.iter().all(|(_, what)| what != gate::OWN_KEY),
        "a key got out: nothing of this run may be uploaded"
    );
    let aside: BTreeSet<&PathBuf> = hits.iter().map(|(file, _)| file).collect();
    for file in &aside {
        let to = asked.out.join("held").join(file);
        std::fs::create_dir_all(to.parent().context("a folder")?)?;
        std::fs::rename(asked.out.join(file), to)?;
    }
    println!(
        "{searched} files searched, no key of the run found, {} set aside",
        aside.len()
    );
    Ok(())
}
