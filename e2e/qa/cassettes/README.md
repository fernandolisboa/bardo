# Cassettes

Recorded answers of every provider, network and media bank Bardo talks to,
for the AI QA (`docs/spec/ai-qa.md`, ADR-0059). A **QA build** answers from
them instead of the network:

```sh
cargo build -p bardo-ui --release --features showcase,qa-replay
cargo run -p bardo-e2e -- cassettes list
cargo run -p bardo-e2e -- cassettes pack target/run claude-key-check openai-text-rate-limited:1 openai-text-prose
BARDO_QA_CASSETTES=target/run target/release/bardo
cargo run -p bardo-e2e -- cassettes check target/run
```

- `pack` makes the folder of one run: the cassettes it names, in the order
  they are tried, with a copy of every file they use. `id:2` plays at most
  twice, so a refusal can come first and a success after it. A plan's
  stand-in gets its files in `stand-ins/<id>/`.
- `BARDO_QA_CASSETTES` names that folder. A QA build reaches the network only
  with `BARDO_QA_CASSETTES=network` and the capture run's guard in place (see
  `docs/spec/ai-qa.md`, *The capture run*). With a
  missing or broken folder, or without the variable, it refuses every request.
- Task Scheduler starts the background agent, which does not get Bardo's own
  environment: set the variable for the Windows user, not only for Bardo's
  process, or the agent refuses what it is asked.
- `check` prints how the run went. It fails when a request had no recording,
  when nothing was asked at all, and when a line of the log cannot be read.
  `requests.jsonl`, in the folder, has every request, with keys and tokens
  cut to their last four characters and no query of a link, and which step answered it, or the
  nearest one and the field that differed.

## A cassette

```toml
[[cassette]]
id = "kling-clip"
call = "Kling clip from its first frame: started, waited for, downloaded"
origin = "written"        # or "captured", with captured_on = "2027-01-31"
capture = true            # the capture run records it; if false, say why
                          # in why_not_captured

[[cassette.step]]
method = "POST"
host = "api-singapore.klingai.com"
path = "/image-to-video/kling-{version}"
answer = "crates/ai/tests/fixtures/kling/submit-submitted.http"
```

| Field of a step | What it is |
| --- | --- |
| `method`, `host`, `path` | Where the request goes. `{anything}` stands for a piece without a slash, `{anything...}` for one that may hold some, `{one\|other}` for one of those named. |
| `query`, `headers`, `body` | The fields that decide the answer, and no others. A body field is a JSON pointer (`"/model"`); the fields of a form are read as one flat object. |
| a field's value | `"gpt-6.{version}"` the whole text, `true` or a number, `{ contains = "input_image" }` a text anywhere inside, `{ present = false }`. |
| `answer` | A recorded response from the repository's root: a `.http` file, or a `.json` file for a plain 200. |
| `media` | A real picture, clip or sound in place of the recording's few bytes: `file`, and `at` for the JSON pointer of its base64. A `.json` or `.txt` file is what a model said, and goes in `at` as it is. A file of `.models/` is in no commit: the workflow fetches it (the model that cuts a product out, 90 MB), and only playing it asks for it. |
| `echo` | What the play was sent and sends back: `{ step = 1, field = "/reference", at = "/projects/0/reference" }` puts that field of the first step's request in this answer, in place of the text at `at`. For a reference Bardo makes up and later looks for. |
| `fails` | Instead of an answer: `not-sent`, or `unanswered`. |
| `wait_ms` | How long the answer takes. |
| `many` | The request may come any number of times, or none, before the next step's. |
| `stand_in` | What a stand-in program or server is given (`player = "stand-in"`). |

A request is answered by, in this order:

1. a cassette already playing, the one started last first: its next step, or
   its `many` step again;
2. the first cassette of the pack with plays left whose first step fits.

What was played is read from `requests.jsonl` each time, so a Bardo that was
closed half-way, or its background agent, goes on where the run was.

## Rules

- A new kind of outgoing call adds its cassette here in the same pull request,
  from the fixtures of its adapter.
- `origin` is `captured` only for what a live call answered; the fixture
  folder's README says which files are. Nothing here holds a real key, account
  or signed address.
- A plan, a network and a failure are not captured, and say so.

## What a recording cannot do

- A recorded answer does not follow the request. A narration's cassette holds
  the timings of its own text, a script's its own story, a JEV decision its own
  options: a journey whose words are its own brings an answer for them.
- Ids are the recordings' own, so two clips made from one cassette get the
  same id.
- `youtube-upload` answers that the whole file arrived: it fits a video sent
  in one piece.
- Signing in to a ChatGPT plan is not replayed. The answer is a token signed
  for that one sign-in, which no recording can hold, and a QA build cannot be
  pointed at the stand-in server yet. A journey starts signed in, with an
  access token that does not expire during it.
- The models Bardo downloads have no cassette: a journey puts them in place
  before it starts. The installer's (`bardo-update-download`) is a line of
  text: a journey downloads an update and never installs it.

`media/` holds small files made with ffmpeg (test patterns and tones, and
the sound of the recordings in `../recordings`);
`answers/` the few answers no adapter has a fixture of.

## The words of the journeys

`texts.toml` and `voices.toml` hold what the writer, the checker and the voices
say about the showcase's videos, so that a journey reads as one story. Both
come from a script, and a new line there is a new recording:

- `answers/texts.py`: scripts (`claude-script`, then `claude-script-again` for
  a second version; `openai-script`, `gemini-script`), an ad's script, the
  checks' notes (`claude-script-check`, `openai-script-check`, the claims and
  the dossier), a scene plan, music prompts, a version in Portuguese and a thumbnail. Each answers one
  call, told by its instructions, whatever the prompt: name it `id:1` where a
  second one has to answer after it.
- `answers/topics.py`, which `texts.py` takes in: the research of a topic, its
  plan and its entries, the story bible, the checks of the entries and of a
  script against them, the review of found pictures, ideas, and the answers of
  Ask Bardo about them. `claude-media-review-run` has fits of 70 and 69 and two
  warnings, for what a run ahead approves by itself.
- `answers/voices.py`: that script read aloud, with pauses a wave can show and
  the time of each letter, by ElevenLabs and by Gemini, and a narration whose
  reading goes wrong, for the narration's check.
