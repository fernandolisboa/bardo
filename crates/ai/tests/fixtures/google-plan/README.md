# Google AI plan fixtures

What a stand-in `agy` (`standin/main.rs`) answers in the Google AI plan
tests (`tests/antigravity.rs`, #577, ADR-0061), one folder a scenario:
`version.txt` for `agy --version`, `login-status.exit` (and `.txt`) for
`agy login --status`, `models.txt` (and `models.exit`) for `agy models`,
`usage.json` (and `usage.exit`) for `agy usage --json`, and `run.jsonl`
for a run with `--input-format stream-json --output-format stream-json`,
with the stand-in's directives (`#read-stdin`, `#sleep`, `#exit`)
between the events.

Recorded on 2026-12-14 from the Antigravity command line 1.5.30 for
Linux (Google's own build, checksum checked against its release
manifest) with no sign-in, in an empty home, and no request sent:

- `agy --version` prints `1.5.30` alone;
- `agy login --status` exits 1 and prints
  `Error: not signed in; run 'antigravity login' to sign in`;
- `agy models` and `agy usage --json` exit 1 with
  `Error: Please sign in to view ...`;
- a run exits 1 with `Error: authentication required. Run 'antigravity'
  to log in, then retry.` on standard error and one `result` event on
  standard output (`not-signed-in/run.jsonl`, as printed), with no
  `init` before it;
- `--settings` takes a file; an unknown key (`unknown setting "..."`) or
  an unknown value (`invalid value for setting "toolPermission"`) fails
  the run before it starts, and Bardo's run settings (`agentMode`,
  `toolPermission: "strict"`, `useG1Credits`, `disableSlashCommands`,
  `permissions.deny`) are all accepted.

Everything else is written from Google's pages read the same day
(*Headless mode*, *CLI reference*, *Settings*, *Permissions*) and the
program's own changelog, because recording it needs a signed-in Google AI
plan: the `init` event's fields (`cwd`, `tools`, `permission_mode`) and
nesting, `step_update` and a successful `result`, the shape of
`agy models` and of `agy usage --json` (the pages do not describe
either), the quota refusal's words (from the changelog), and an unknown
model's error. Whether `init` comes before the first message on standard
input is not known: `signed-in` sends it first, `init-after-input` only
after the message. The real-plan checks of the regression pass (#233)
record the real answers; replace these with them.

## Text runs (#578)

The `write-*` scenarios are the text requests of the Google route, written
from the same pages (not recorded): `write-prose` answers in
`step_update` text and a `result` with its `usage`; `write-json` answers
in `structured_output` (the stand-in copies the `--json-schema` file to
`schema.json` in its log folder); `write-json-missing` has a `result`
with no `structured_output`; `write-cut` stops at the answer's token cap
(`finished_reason: "max_tokens"`); `write-quota-midway` writes text and
then fails for the quota; `write-rate-limit` refuses for a short rate limit (never moved to the key); `write-tree` starts a child process
(`#child`) that sleeps, so a cancelled run must end the whole tree.
`quota`, `not-signed-in`, `unknown-model`, `dies`, `init-after-input`,
`loose-tools`, `tool-ran` and `silent` serve the text runs too. The
real-plan checks (#233) record the real answers.
