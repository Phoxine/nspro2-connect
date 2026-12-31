---
name: release
description: Prepare, review, or publish an NSPro2 Connect release, including release documentation, Windows candidate packaging, and verification of the public download.
---

# Release NSPro2 Connect

Confirm the requested release and stage, the current revision on `origin/main`, and any existing tag, candidate run, or published release. Check that the tag, approval environment, and changelog selector in the [release runbook](../../../docs/release.md) and [GitHub Actions workflow](../../../.github/workflows/release.yml) match the requested release. Resolve any mismatch through a preparation PR before tagging. Treat a local build as a packaging check. The reviewed artifact from the tagged workflow is the release candidate.

## Prepare before tagging

- For a packaging preflight, use the runbook's local Windows x64 build from a clean checkout. Review the four assets, build and link evidence, executable hash, and embedded third-party notices.
- If a clean Windows 11 x64 test environment is available, run pre-acceptance as a standard user before merging the preparation PR. Build the local package from the PR revision if the PR changes the package. Check startup and any runtime prerequisites, Simulation, paired Input test, exit cleanup, and offline third-party notices. Resolve issues found in this test before merging. Repeat acceptance on the tagged workflow candidate before approving publication.
- Review the matching entry in [CHANGELOG.md](../../../CHANGELOG.md) against verified behavior. The workflow uses that entry for the GitHub release notes. Keep the changelog, five top-level READMEs, and five user guides consistent on the supported platform, download assets, checksum instructions, and WinUHid requirements. Record any runtime prerequisite observed during acceptance in all five guides.
- Use a [`release/<tag>-<description>` branch](../../../docs/development.md#github-flow) for changes that prepare an upcoming release. Follow the [PR workflow](../create-pr/SKILL.md). Finish any needed source or documentation changes before tagging. Keep the published download status tied to the verification below.
- Verify the release environment, maintainer approval requirements, tag protection, and review key configuration before pushing the tag, which starts the candidate workflow. Keep credentials, key material, and private evidence out of PRs and public artifacts. Confirm authorization for any remote settings change or tag creation or replacement. Once setup is verified, push the authorized tag at the reviewed revision.

## Review and publish the tagged candidate

- Record the workflow run and attempt, tagged commit, and executable SHA-256. Review distribution evidence and test that exact candidate on clean Windows 11 x64 as a standard user. Verify Simulation, paired Input test, exit cleanup, and offline third-party notices against the packaged text. Validate Game bridge with a verified WinUHid package when available. Otherwise, limit release acceptance claims to the verified modes and state the Game bridge prerequisites.
- Confirm authorization before approving publication of the reviewed run and artifact. If a fix is required, follow the runbook's PR and replacement-candidate procedure. Review the new candidate before approval.

## Verify after publishing

Download the four public assets. Match the executable hash to the reviewed candidate and verify startup from the public download. Then update the download status in the five READMEs and five user guides through a follow-up PR. Report the release URL, revision, verification results, and any remaining hardware checks.
