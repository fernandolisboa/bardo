# Calibration runs

Whether the AI QA's reviewers can be believed (`docs/spec/ai-qa.md`, *Reviewers judge the evidence*; the set is `e2e/qa/calibration/`). The bar: at least 90% of the planted defects caught, at most 5% of the right checks failed.

| Date | Model, effort | Reviewers | Caught | False failures | Can't tell, of what is right | Run |
|---|---|---|---:|---:|---:|---|
| 2027-01-01 | Claude Opus 5.6, medium | 4 (two batches of 34 checks, two each) | 68 of 68 | 0 of 68 | 1 of 68 | [53078728869](https://github.com/fernandolisboa/bardo/actions/runs/53078728869) |

## 2027-01-01

The bar is met: Claude Opus 5.6 with this brief may close checks.

- No planted defect got past even one reviewer. Every `why` was read: each names the defect that was planted, none another.
- The one *can't tell* is K.14 on the right picture: it shows the first step of a tour, which has no Back, and the reviewer wanted a later one. The other reviewer passed it. A check about several steps needs a picture of more than one.
- Under `also` the reviewers named what no check asked: a tooltip of the navigation over the start of a title, because the pointer stays where the runner last pressed. A journey whose picture needs that corner moves the pointer away first.
- About 561,000 tokens for the 136 verdicts, 4,100 each, and about a minute and a half for each reviewer. No provider is paid: the reviewers run on a Claude plan.

What it does not say: each defect is in one place and shows in one picture at full size. Fainter ones, and those that only a sequence tells, are behind the second reviewer and the harness's own conditions.
