# AGENTS.md

## Project overview

NSPro2 Connect lets you use one Nintendo Switch 2 Pro Controller over Bluetooth as a virtual Xbox controller on Windows 11 x64. It supports input testing, button and keyboard remapping, Steam screenshots, game rumble, battery monitoring, manual reconnection and 3.5 mm headphone playback.

## Find guidance by task

- **Code and design.** Start with the [architecture code map](ARCHITECTURE.md#code-map) and [documentation index](docs/index.md).
- **Build and test.** Use the [development guide](docs/development.md).
- **Plan complex work.** Use the [execution plan guide](docs/PLANS.md).
- **Document behavior, investigate an issue, or review changes.** See the [workflow index](docs/codex/workflows.md).
- **External data, credentials, or Windows privileges.** See the [security rules](.codex/rules/security.md).

## Development and testing

- Keep protocol parsing and input mapping testable without hardware. Cover affected behavior with focused tests, including truncated reports, input boundaries, or disconnect and reconnect behavior when relevant.
- Use the actual project commands in the development guide. Report automated tests, Windows-target build checks, and Windows hardware verification separately.
- Keep Nintendo protocol details in the protocol layer, platform calls in adapters, and GUI event handling outside the input path. Consult [architectural boundaries](ARCHITECTURE.md#architectural-boundaries).
- Apply Rust's standard formatting and naming conventions. Document safety invariants at Windows API or driver FFI boundaries.

## Subagent Orchestration Strategy

Use specialized subagents for independent work when delegation is available and authorized under higher-priority session instructions. Scope assignments to avoid overlapping edits.

- Use `explorer`, when available, for focused read-only exploration of unfamiliar modules or cross-layer dependencies.
- Use `tech_researcher` for read-only comparisons of uncertain BLE, virtual controller, Windows API, audio, or dependency choices.
- Use `test_runner` for independent Cargo checks or CI failure analysis. Keep pre-push validation and hardware checks in the primary session.
- Use `test_doc_worker` for focused Rust tests or feature documentation needed after implementing behavior. Assign only the relevant test and documentation paths.
- When review is requested or before finalizing a change or running pre-push validation, use the project [review skill](.agents/skills/review/SKILL.md) from a regular Codex session to dispatch `code_reviewer`.

Keep hardware operations and repository delivery in the primary session. See the [delegation workflow](docs/codex/workflows.md#subagent-delegation) for role boundaries, validation, and reporting.

## Git workflow

- Follow [GitHub Flow](docs/development.md#github-flow). Once `origin/main` exists, start each change in a [task worktree](.agents/skills/create-worktree/SKILL.md) from the fetched base. Keep read-only work in place. During initial repository preparation, preserve the staged selection and leave publication to the owner.
- Submit changes through [pull requests](.agents/skills/create-pr/SKILL.md). Never push directly to an existing `main`. Require passing CI and [human review](docs/codex/workflows.md#pull-request-review) before merge.
- Preserve unrelated changes. Never discard work or rewrite remote history without explicit authorization. Commit and push only within the user's authorization.
- Before an authorized push, review the intended changes. Let the [pre-push hook](docs/development.md#cargo-checks) run `sh scripts/check.sh` once, or run it manually before pushing if the hook is inactive. Report failures and identify checks that require Windows hardware or a separate environment.
- Merge only with authorization.

## Project documentation

Follow the documentation index for language and ownership. Keep release claims and hardware capabilities tied to verified evidence. Update the owning document when a change affects behavior, architecture, setup, or validation. See the [documentation index](docs/index.md#writing-and-reviewing-documentation).
