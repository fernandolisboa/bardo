# Running the capture (#540)

What it is and why it is safe: `docs/spec/ai-qa.md`, *The capture run*. This page is what to do. **It pays real providers**: up to about US$ 59 for everything, never more than the ceiling of US$ 67 over all its runs.

## Before

1. The environment `qa-capture` exists, takes only `main`, has a required reviewer and holds the nine secrets of the spec. The workflow refuses to start without the reviewer and the branch rule.
2. Each account has its credit, and a spending limit where the provider has one. Kling needs its two packages, ElevenLabs a plan with music and cloned voices.
3. Read every provider's price page: `cargo run -p bardo-e2e --features qa-capture -- capture prices` lists them. Hold them against `crates/app/data/rates.toml` (G08.01). If one changed, change the rate and the step's `most_usd` first.
4. See what it would do: `cargo run -p bardo-e2e --features qa-capture -- capture plan`.

## Start

**Actions › QA capture (pays real providers) › Run workflow**, on `main`, with the day the prices were read. The first two jobs rehearse the whole run and write what it may cost in the run's summary. Then the run waits: open it, read the summary, and approve it in **Review deployments**. It may take up to five hours.

To begin small, name a few steps, such as `key-checks,jev,claude-text`; the next run leaves out what this one paid for.

Never press **Re-run all jobs** or **Re-run failed jobs**: no job of a second attempt starts. Start a new run.

## If it stops half-way

What it paid for is in its ledger, and a new run goes on from there. A step that failed after paying is not made again by itself: read why in `run.json`, then name it in **again**, which pays for it once more.

If a run asked something and left no ledger (its machine died), the next refuses to start. Read the accounts' usage pages, take what it cost off **ceiling_usd**, and name the run's number in **accounted_runs**.

`in-flight.txt` in the result names what was paid for and did not come back: look for it on the provider's site before paying again.

If the secret gate stops it, one of the keys got out: nothing but the ledger is uploaded, and what was made is lost. Revoke the key and find what wrote the key before running anything again.

## After

| Artifact | What is in it | Kept |
| --- | --- | --- |
| `capture-cassettes` | The recordings, drafts, what each account should have billed, how each step ended | 90 days |
| `capture-videos` | `videos`: the golden video and highlights. `listen`: every sound a person should hear (M17) | 90 days |
| `capture-result` | All of it, with the evidence of each step | 14 days |
| `capture-ledger-<run>`, `capture-made-<run>` | What a later run reads | 90 days |

1. Download `capture-cassettes` and run `cargo run -p bardo-e2e --features qa-capture -- capture merge <folder>/cassettes`. It puts the recordings in `e2e/qa/cassettes`. Open a pull request with them. A draft (`drafts.toml`) is a request of a whole video: finish by hand the ones a journey needs.
2. The bugs the run opened are answers whose shape differs from the written one: correct the fixture or the adapter.
3. Give each step's evidence to the reviewers, with the checks `e2e/qa/capture.toml` names for it.
4. The table of what each account should show is in the run's summary, linked from #226 (M14).
5. Revoke the keys once the pass is over.
