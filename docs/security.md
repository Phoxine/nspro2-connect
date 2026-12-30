# Security and evidence

## Third-party security verification

Verify third-party open-source code and data before running, importing, adding to tests, adapting, or taking a dependency on them. This includes source code, build and installation scripts, packages, binaries, protocol tables, and packet samples. Controlled execution in an isolated environment may be part of verification.

1. **Confirm provenance.** Identify the upstream source, pin a version or commit, and record the files and intended use. Verify available signatures or checksums against trusted upstream records. For drivers, verify the release source and signature.
2. **Inspect before execution.** Review installation and build scripts, permissions, network and file operations, dependencies, and known vulnerabilities. Inspect data without executing its contents. Check its format, lengths, fields, and provenance, and confirm samples are free of credentials, private captures, and unnecessary device identifiers.
3. **Test in isolation when needed.** After static inspection, run any necessary verification in an isolated environment without project credentials and with the minimum permissions required. When adding packages, check locked dependencies with `cargo-audit` or an equivalent tool.
4. **Record the adoption decision.** Record the scope, results, and decision in the corresponding plan or research notes. Identify which findings came from upstream and which were confirmed locally. If provenance is uncertain or risks remain unresolved, defer adoption and record the blocker. Review license terms for the files and dependencies used before external distribution.

See the project rules for confidential data, Windows permissions, and driver operations. [Project security rules](../.codex/rules/security.md)

## Local evidence

Keep raw captures in `captures/raw/`, logs in `logs/` and machine-specific experiments in `local/`. These directories are ignored. Extract only the report bytes needed for each test. Review for identifiers and private content, document provenance and expected controls, and commit only sanitized samples under `crates/nspro2-core/tests/fixtures/`. Keep reproducible commands and results in local test notes.

## Distribution notice review

The review checks the Rust standard library notices in the `rust-docs` component. From the workspace root, install it once for the pinned toolchain with `rustup component add rust-docs`. With the locked Cargo archives cached, run the review and its automated checks in PowerShell.

```powershell
./scripts/New-PlaybackEvidence.ps1 -DistributionReview
./scripts/Test-DistributionNotices.ps1
```

The generator reads [tracked license evidence](../resources/licenses/) and writes `target/d20-notices/THIRD-PARTY-NOTICES.txt`. It uses Cargo offline and checks the dependency tree, lockfile, source archives, upstream license texts and Rust standard-library notices. Review version or evidence changes before updating the pinned digests. This review does not authorize distribution of the application, runtime, or driver.

The [standard release](release.md) uses `-DistributionReview -StandardRelease` to select the default playback dependency graph from the reviewed inventory. Its notices are written to `target/standard-notices/THIRD-PARTY-NOTICES.txt`. The release build embeds that notice for offline viewing and attaches the same bytes as a separate download. Review the final executable's link evidence before release.

The [unsigned catalog comparison](../scripts/test-winuhid-catalog.cpp) requires private synthetic fixtures. It is excluded from the public validation steps. Never sign or install those test packages.
