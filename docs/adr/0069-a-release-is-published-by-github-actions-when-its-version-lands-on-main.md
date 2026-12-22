# ADR-0069: A release is published by GitHub Actions when its version lands on main

- Status: Accepted
- Date: 2026-12-22
- Amends: ADR-0009 (decision 7: a tag drafted the release, and publishing it was a person's call)

## Context

A pushed `v*` tag used to build the installer and draft a release. The tag, the notes and the publishing were done by hand from a computer with push rights, after the release pull request had already been reviewed and merged. The extra steps added no check of their own, and they had their own failures: the tag waited for a computer to be on, the notes were assembled by hand, and when GitHub answered 500 to the draft's creation it had made the draft all the same, so a retry left two.

## Decision

1. **Merging the pull request that raises the workspace version releases it.** That pull request is opened only when the maintainer asks for a release; the request is the authorization, and nothing asks again.
2. **The Release workflow runs on every push to main and first makes a plan** (`cargo xtask release-plan`). It goes on only when the version has no tag and no release, is newer than every released one, and both change logs have no entries left under *Unreleased*. Every other push ends there. Runs wait for each other, in order, and none is dropped.
3. **The release commit gets main's checks again, inside the same run**: `ci.yml` and `windows-e2e.yml` are called as reusable workflows. The runs a push starts are cancelled or replaced by the next merge, so a release cannot depend on them.
4. **What is published is the installer those checks installed and drove**, not another build of the same commit.
5. **The tag is created by publishing the draft**, in one call, after the draft holds both files and GitHub's own digests match the built ones. Until that call nothing is visible, and a failed run leaves at most a draft, which the next attempt deletes. After an error that may still have done its work, the state is read back before anything is sent again.
6. **The notes come from the two change logs** (Portuguese, then English) with a fixed text on how to install.
7. **A released version's section is closed.** The plan compares the newest released section with the one at its tag and fails, on pull requests too, when it names an issue the released one does not.
8. **Only the publishing job's token can write**, and it exists only on main. Pull requests get the plan alone, with a token that reads. A manual run rehearses: it does the same work on a draft under a `rehearsal-` tag name and deletes it.

What the app's update reads (ADR-0011) does not change: `releases/latest`, the `vX.Y.Z` tag, `Bardo-Setup-<version>-x64.exe` and its `.sha256`. The installer stays unsigned.

## Consequences

- A release needs no computer but GitHub's, and takes about as long as main's checks.
- A mistaken version bump that merges is a published release. The plan runs on the pull request, but it cannot tell a wanted version from an unwanted one: whoever merges must.
- Tags are now lightweight; the older ones are annotated. Nothing reads the difference.
- GitHub does not let a workflow's token tag a commit whose workflow files differ from main's. When a merge changes them while a release is being made, publishing is refused, with nothing left behind but the draft. The run of that later merge, which was waiting, then releases the version from its own commit, unless it added entries under *Unreleased*. `docs/releasing.md` says what to do then.
- The release commit's checks run twice, once for the push and once for the release.
