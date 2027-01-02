# Development and validation

Start with [Windows setup](#windows-setup-and-preflight) for desktop builds. The portable core checks need neither a controller nor a driver.

The [user guide](user-guide/README.md#download-and-run) covers the prebuilt standard EXE. Use this guide to build from source or to validate a release candidate.

| Task | Guide |
| --- | --- |
| Check the GUI, CLI, audio, and performance | [Testing](testing.md) |
| Prepare WinUHid for game input | [Driver setup](driver-setup.md) |
| Review dependencies, distribution notices, or diagnostic data | [Security and evidence](security.md) |

Run commands from the workspace root. The default build includes `playback`. Use `--no-default-features` to omit headphone output or `--features audio-probe` for audio experiments. The experimental `offline-bundle` needs additional private inputs and cannot be built from a public checkout alone. Avoid `--all-features` for application builds.

## Setup

Use Git and Rust 1.100.1 with Cargo, rustfmt, and Clippy. This is both the minimum version in `Cargo.toml` and the development toolchain pinned in `rust-toolchain.toml`. From the project root, run `rustup show active-toolchain` and `rustc --version` to confirm the pin is active. If a system installation takes precedence, put Rustup's Cargo bin directory first on PATH. Verify the other tools with `cargo --version`, `cargo fmt --version`, and `cargo clippy --version`.

Run all commands from the [workspace root](../Cargo.toml). `cargo build --locked` builds the default member `nspro2-connect`, and `cargo run --locked -- --version` checks the CLI. The four example entry points live in `crates/nspro2-connect/examples/`. They call the [core and adapter libraries](../ARCHITECTURE.md#code-map). See the [test guide](testing.md) for probe commands and hardware checks. Use `--workspace` to include the libraries’ own tests. The default build and full checks require CMake on PATH and a C compiler for bundled libopus.

## Quality checks

The [quality workflow](../.github/workflows/quality.yml) runs four checks on every PR to `main`. Reproduce them from the repository root in Bash with actionlint 1.7.12, cargo-deny 0.22.3, Node.js 22 or later and lychee 0.25.0.

```bash
actionlint -shellcheck=
cargo deny --locked check licenses bans sources
cargo deny --locked --no-default-features check licenses bans sources
cargo deny --locked --features audio-probe check licenses bans sources
git ls-files -z -- '*.md' | xargs -0 npm exec --yes --ignore-scripts --package=markdownlint-cli2@0.25.0 -- markdownlint-cli2
git ls-files -z -- '*.md' | xargs -0 lychee --offline --include-fragments
```

Workflow Lint disables optional ShellCheck integration for consistent results. Cargo Deny uses the [Windows x64 dependency policy](../deny.toml) for all three configurations. It checks license approvals and sources, warns about duplicate versions, and limits the font license exception to `epaint_default_fonts`. The RustSec audit and release notice checks remain separate.

Markdown Lint accommodates long lines, language navigation, templates, bold notices and the HTML elements used by the guides. Documentation Link Check checks local files and fragments offline. Both commands use tracked Markdown so private execution plans stay local.

## Windows setup and preflight

1. Install Git for Windows to clone and update the repository. Open the project root in native Windows PowerShell for the checks below.
2. Install Microsoft C++ Build Tools with the **Desktop development with C++** workload, including MSVC x64 tools and a Windows SDK. Include **C++ CMake tools for Windows** or install CMake separately. Verify `cmake --version` in the same shell used to run Cargo. [Microsoft's Rust setup guide](https://learn.microsoft.com/en-us/windows/dev-environment/rust/setup)
3. Install Rustup with the x64 MSVC toolchain. From the project root, Rustup uses `rust-toolchain.toml` to select Rust 1.100.1 with rustfmt and Clippy. [Rust installation guide](https://rust-lang.org/learn/get-started/)
4. Check the tools and run the current executable from the project root.

   ```powershell
   git --version
   rustc --version --verbose
   cargo --version
   cargo fmt --version
   cargo clippy --version
   cargo run --locked -- --version
   ```

   Confirm the Rust host is `x86_64-pc-windows-msvc` and the current executable prints `nspro2-connect 0.1.0`. This checks compilation and linking. Record the command and any failure before proceeding to hardware tests.

## Prepare offline third-party notices

From the workspace root in Windows PowerShell, prepare the default Windows x64 MSVC playback notice once.

```powershell
rustup component add rust-docs
cargo fetch --locked --target x86_64-pc-windows-msvc
./scripts/New-PlaybackEvidence.ps1 -DistributionReview -StandardRelease
cargo run --locked
```

Open **Settings → Third-party notices** and select the project, dependency or Rust tab. With the build dependencies already downloaded, the same command works offline. The preparation script writes the reviewed attachment and a verified cache in the checkout's `target/standard-notices/`. Cargo uses that location even when `CARGO_TARGET_DIR` points elsewhere. Each worktree has its own cache. Rerun the preparation after changing branches if the lockfile, features, evidence, generation scripts or Rust pin changed. Cargo falls back to the preparation instructions and online license link if the cache is missing or invalid.

A default playback build can explicitly select a notice file with `NSPRO2_STANDARD_NOTICES`. A missing, blank or invalid UTF-8 override fails the build. Unset it to resume using the local cache. Builds with `--no-default-features` or `--features audio-probe` offer the online link. The private bundle embeds its separately reviewed notice.

## GitHub Flow

Once the first reviewed snapshot exists on `origin/main`, use a separate worktree and branch for each change. Choose a short branch name with the prefix that matches the change.

| Prefix | Branch format | Use |
| --- | --- | --- |
| `feat/` | `feat/<description>` | New product feature |
| `fix/` | `fix/<description>` | Bug fix |
| `chore/` | `chore/<description>` | Development tooling, CI, or repository maintenance |
| `docs/` | `docs/<description>` | Documentation updates |
| `release/` | `release/<tag>-<description>` | Preparation for an upcoming release |
| `refactor/` | `refactor/<description>` | Code refactoring without functional changes |
| `test/` | `test/<description>` | Test coverage or test maintenance |

Place new task worktrees in `nspro2-connect-worktrees/<task-slug>/` next to the primary checkout. For example, use `nspro2-connect-worktrees/setup/` for the `docs/setup` branch. Run the following example from the primary checkout in a POSIX shell. On Windows, use Git Bash for this block. From a task worktree, locate the primary checkout with `git worktree list` before choosing the absolute destination.

```sh
git status --short --branch
git worktree list
git fetch origin &&
worktree_parent="$(cd .. && pwd -P)" &&
worktree_root="$worktree_parent/nspro2-connect-worktrees" &&
mkdir -p "$worktree_root" &&
git worktree add --no-track -b docs/setup "$worktree_root/setup" origin/main &&
cd "$worktree_root/setup"
```

Review the diff, stage only intended paths and check `git diff --cached --check` before committing. Run the [push checks](#cargo-checks) and push the task branch with `git push -u origin HEAD`. Open a PR against `main` with the change, validation results and remaining hardware checks. Keep the branch up to date with the base. Use a normal merge from `origin/main` if needed and repeat validation.

The [PR workflow](../.github/workflows/pr.yml) runs on every PR to `main`, including documentation changes. **Windows x64** runs the shared checks and explicitly builds all three public configurations. **Dependency audit** checks the locked dependencies against RustSec. Both checks must pass. The workflow also runs four jobs on every PR.

- **PowerShell Tests** runs the [synthetic validation fixtures](testing.md#session-and-latency-tools) in Windows PowerShell.
- **Distribution Evidence** generates standard release notices, verifies the full reviewed inventory and tests rejection of missing or changed evidence. Follow the [distribution notice review](security.md#distribution-notice-review) when a dependency update changes `Cargo.lock`.
- **Release Build** runs `cargo build --locked --release --target x86_64-pc-windows-msvc` with default playback, checks that the EXE embeds the complete notice from the local cache, and compares `--version` with Cargo metadata. Packaging and publication stay in the tag workflow.
- **Core Linux** runs `cargo test --locked -p nspro2-core` on Ubuntu 24.04 with the pinned toolchain and default Core features.

The Windows x64, Release Build and Core Linux jobs cache Cargo registry downloads, indexes and Git databases by OS, job, toolchain file and lockfile. A cache miss triggers normal downloads. CI does not exercise controllers, drivers or games.

Follow the [review and merge policy](codex/workflows.md#pull-request-review). After merge, GitHub deletes the source branch in this repository. Before manually removing a worktree, confirm its latest commit was merged and check for unsaved edits, untracked files and ignored data you need to keep.

## Rust compatibility

The [compatibility workflow](../.github/workflows/compatibility.yml) checks the default features on Windows x64 every Monday at 03:17 UTC and on manual dispatch. To reproduce with the current stable compiler, follow the Windows setup above and run these commands from the repository root.

```sh
rustup toolchain install stable --profile minimal --no-self-update
rustc +stable -vV
cargo +stable test --locked --workspace --all-targets
cargo +stable build --locked --workspace
```

If a command fails, repeat it without `+stable` to compare the pinned compiler on the same revision. Record both compiler versions and the first failing step. This check and the [Core coverage report](testing.md#core-coverage) are advisory.

## Cargo checks

From the project root, enable the [pre-push hook](../.githooks/pre-push) once per trusted clone. Check for an existing hooks path first, since changing it replaces the active hook directory for this repository.

```sh
git config --get core.hooksPath
git config --local core.hooksPath .githooks
```

The first command prints nothing when unset. Git runs [the shared script](../scripts/check.sh) once per task branch push. It checks formatting, builds and tests the core separately, inspects its dependency tree, runs workspace Clippy with warnings denied and all-target tests for the default (`playback`), `--no-default-features` and `audio-probe` configurations, and checks the CLI version. The first failure blocks the push. Fix the reported issue and retry. To run the same checks manually, use `sh scripts/check.sh` in a POSIX shell or Git Bash on Windows.

Checks use the current working tree, including uncommitted edits. For results specific to the pushed commit, use a clean checkout of that revision. Record the actual compiler version and host. Keep `Cargo.lock` in version control for locked builds. Cargo writes generated output under the ignored `target/` directory.

To verify the portable code without a controller, GUI or driver, run the following checks. Inspect the dependency tree for unexpected platform or UI dependencies.

```sh
cargo build --locked -p nspro2-core
cargo test --locked -p nspro2-core
cargo tree --locked -p nspro2-core --all-features
```

For a Windows x64 build comparison, run the following commands in Git Bash. The final iteration leaves the playback executable in `target/x86_64-pc-windows-msvc/release/`. The default and audio-free builds omit the `audio_probe` example. Save each build before the next iteration if you need to compare executables. Record portable tests, Windows builds and hardware results separately.

```sh
build_windows() {
    cargo build --locked --workspace --target x86_64-pc-windows-msvc --release "$@" || exit 1
    cargo build --locked --workspace --target x86_64-pc-windows-msvc --examples "$@" || exit 1
}
build_windows --no-default-features
build_windows --features audio-probe
build_windows
```

## Dependency updates

[Dependabot](../.github/dependabot.yml) checks Cargo and GitHub Actions weekly. It groups minor and patch version updates by area so reviewers can test or revert one group independently. Major updates stay separate. Repository administrators manage the dependency graph, alerts and security updates separately in GitHub.

| Group | Dependencies |
| --- | --- |
| Bluetooth | `btleplug` |
| Audio | `opus` |
| GUI | `eframe`, `winit`, `raw-window-handle` |
| Windows | `windows`, `windows-sys` |
| Async | `tokio`, `futures-util` |
| Other Cargo | Remaining crates, currently including `cc`, `libloading` and `toml_edit` |
| GitHub Actions | All workflow actions |

Dependabot uses the first matching group. Add new Cargo groups before the `cargo-other` wildcard. For crates below 1.0, check release notes for breaking changes even in minor updates.

Review the lockfile or action changes, verify full action commit pins and inspect PR checks before manual merge. For missing proposals, check the Dependabot update log for the affected ecosystem. For failed checks, reproduce the failure at the proposed revision and resolve or split incompatible updates before merging. The PR RustSec audit still runs independently.

## Standard v0.1.0 release

Use the [release procedure](release.md) to build, review and publish the Windows 11 x64 candidate. The release workflow uses the default playback build.
