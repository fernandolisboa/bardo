# Releasing Bardo

GitHub Actions releases a version when the pull request that raises it lands on main (ADR-0069).

**Merging that pull request publishes it to every installed Bardo. Open it only when the maintainer has asked for a release.** That request is the authorization: nothing asks again after the merge.

## The release pull request

1. Raise `version` under `[workspace.package]` in `Cargo.toml` (`MAJOR.MINOR.PATCH`), and run `cargo metadata --format-version 1 > /dev/null` so `Cargo.lock` follows for the workspace's own packages. Nothing else in `Cargo.lock` should change.
2. In `CHANGELOG.md` and `CHANGELOG.pt-BR.md`, rename `## Unreleased` to `## X.Y.Z`. Check that every merged change since the last tag is there: `git log --format=%s vA.B.C..main`.
3. Add what the version needs said: `### Privacy` when the policy changed, `### Upgrading from A.B.C`.
4. The **Plan** check reads the version and the change logs as the release will. Its `release-notes` artifact is the text that will be published: read it.
5. Merge when the checks are green.

To rehearse first, run the **Release** workflow by hand on the branch: it does everything except the tag and the published release.

## What happens after the merge

The Release workflow plans, runs CI and the Windows end to end checks on the merged commit, and publishes the installer they tested. It takes about as long as those checks. The release is out when the **Publish** job is green, and it has then confirmed that the tag is on the commit and that `releases/latest` answers with it.

Entries for later changes go under a new `## Unreleased`, above the released version. The plan fails when one is added under a version that is already out.

## When it fails

Nothing is visible until the last call, so a failed run published nothing. At most it leaves a draft, which the next attempt deletes.

- **A check failed for a passing reason.** Re-run the failed jobs of that run. A job that froze until its timeout is re-run once without being asked. A re-run that comes after a higher version is out publishes nothing and fails.
- **A check found a real problem.** Merge a fix. The version has no release yet, so that merge releases it, from its own commit. An entry for the fix goes under `## X.Y.Z`, not under *Unreleased*.
- **The plan warns that the change logs hold unreleased entries.** Other work merged after the release that failed. Either re-run the failed jobs of the release's own run, or merge a pull request that moves those entries under `## X.Y.Z`.
- **Publishing answers 403 or 404.** A later merge changed the workflow files, and the workflow's token may not tag a commit whose workflow files are not main's. That merge's own run releases the version next; if it warns about unreleased entries instead, move them under `## X.Y.Z`.
- **A draft made by a person stops it.** Publish or delete that draft, then re-run the failed jobs.
