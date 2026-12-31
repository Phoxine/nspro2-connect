# Codex Workflows

The repository keeps its Codex configuration in [`.codex/config.toml`](../../.codex/config.toml). Roles are defined in `.codex/agents/`, project skills in `.agents/skills/`, and command policies in `.codex/rules/`. Discovery depends on the active Codex workspace and project trust settings. The local shell, Cargo, and Windows toolchain requirements are described in the [development guide](../development.md).

## Subagent delegation

Give each agent a clear outcome, the intended checkout, and any file boundaries. Assign disjoint paths for concurrent edits.

| Role | Use when |
| --- | --- |
| `explorer` | When available in the session, delegate focused read-only questions about unfamiliar modules or dependencies across protocol, mapping, and platform layers. |
| [`code_reviewer`](../../.codex/agents/code_reviewer.toml) | Before finalizing a change or running pre-push validation, delegate a read-only review of all files changed for the task. Check relevant correctness, regressions, module boundaries, Windows integration, FFI safety, security, performance, concurrency, and CI. Follow the [review outcomes](../../.agents/skills/review/SKILL.md#output-format) and [remediation loop](../../.agents/skills/review/SKILL.md#remediation-loop). |
| [`tech_researcher`](../../.codex/agents/tech_researcher.toml) | Delegate read-only research on uncertain BLE, virtual controller, Windows API, audio, or dependency choices. Compare compatibility, implementation effort, architectural fit, and risks. Assign alternatives independently when useful. |
| [`test_runner`](../../.codex/agents/test_runner.toml) | Delegate independent Cargo checks or failure analysis using the development guide or CI commands. Report portable checks, Windows-target checks, and hardware verification separately. [Development guide](../development.md) |
| [`test_doc_worker`](../../.codex/agents/test_doc_worker.toml) | After implementing behavior, delegate focused Rust unit tests alongside the code or integration tests in `tests/`. Assign relevant feature documentation using the repository's language and ownership conventions. [Documentation index](../index.md#writing-and-reviewing-documentation) |

- **Role validation.** For a new or modified role, verify registration and check behavior on a representative dispatch when authorized and available. Record any runtime checks that could not run. [Validate subagent](../../.agents/skills/validate-subagent/SKILL.md)
- **Primary session.** Handle driver installation and removal, live controller and Steam verification, pre-push validation, and fixes from that validation. Run hardware checks on the Windows host connected to the device.
- **Final report.** When subagents were used, include a concise `### 🤖 Subagent Execution Summary` with each agent's assigned scope, main outcome, and any material verification gaps.

## Pull request review

Use [GitHub Flow](../development.md#github-flow) for every change to an existing `main`. Review the current PR diff and check results after each update. A maintainer may review and merge their own work. For external contributions, require explicit maintainer approval of the current revision before merging. The maintainer performing the merge checks this manually because the repository allows self-merge. CodeRabbit is optional.

The GitHub ruleset for `main` requires a PR, resolved conversations, an up-to-date branch and passing **Windows x64** and **Dependency audit** checks from GitHub Actions. Keep the minimum approval count at zero to allow maintainer self-merge. The maintainer chooses a merge commit, squash merge or rebase merge for each PR.

For the first documentation PR, verify that both checks start, pending checks block merging and review conversations must be resolved. Record the reviewed revision, reviewer, check results and merge eligibility. After an authorized merge, verify automatic deletion of the source branch in this repository.

## Skills

| Task | Skill |
| --- | --- |
| Start an isolated change | [Create worktree](../../.agents/skills/create-worktree/SKILL.md) |
| Submit a PR or respond to review | [Create PR](../../.agents/skills/create-pr/SKILL.md) |
| Prepare, review, or publish a release | [Release](../../.agents/skills/release/SKILL.md) |
| Diagnose and fix a reported issue | [Fix issue](../../.agents/skills/fix-issue/SKILL.md) |
| Document a feature or contract change | [Document feature](../../.agents/skills/document-feature/SKILL.md) |
| Review a change | [Review](../../.agents/skills/review/SKILL.md) |
| Validate skill instructions or agent roles | [Validate skill](../../.agents/skills/validate-skill/SKILL.md) · [Validate subagent](../../.agents/skills/validate-subagent/SKILL.md) |

Prefix rules match specific argument orders and spellings. They cannot cover every shell alias or protect remote history on their own. Check the rules with the following examples. The checker evaluates tokens without running the example command. Expect a forbidden decision for the first example and no matching project rule for the second.

```sh
codex execpolicy check -r .codex/rules/default.rules -- Remove-Item -Recurse -Force example
codex execpolicy check -r .codex/rules/default.rules -- git push origin main
```

Git runs the [local pre-push checks](../development.md#cargo-checks) independently of Codex once enabled. See the [security guidance](../../.codex/rules/security.md) and [command rules](../../.codex/rules/default.rules).
