# Codex Workflows

The repository keeps its Codex configuration in [`.codex/config.toml`](../../.codex/config.toml). Roles are defined in `.codex/agents/`, project skills in `.agents/skills/`, and command policies in `.codex/rules/`. Discovery depends on the active Codex workspace and project trust settings. The local shell, Cargo, and Windows toolchain requirements are described in the [development guide](../development.md).

## Subagent delegation

Delegate work that can be completed independently when the session allows it. Give each agent a clear outcome, the intended checkout, and any file boundaries. Assign disjoint paths for concurrent edits.

| Role | When to delegate | Assignment and expected result |
| --- | --- | --- |
| `explorer` | During investigation, when a focused question about an unfamiliar code path can be answered through read-only exploration. | Give it the question and any known entry points. Ask for the dependency path across protocol, mapping, and platform layers, with file references. |
| [`code_reviewer`](../../.codex/agents/code_reviewer.toml) | When review is requested, or when the diff is ready for independent review before finalizing a change or running pre-push validation. | Assign the complete review scope, comparison point, and task context. Include relevant performance, concurrency, and CI concerns. Follow the [review skill](../../.agents/skills/review/SKILL.md#review-changes) for dispatch, findings, and re-review. |
| [`tech_researcher`](../../.codex/agents/tech_researcher.toml) | Before choosing an approach when compatibility, architectural fit, or implementation trade-offs are unresolved. | Provide the options and constraints. Ask for a read-only comparison of compatibility, implementation effort, architectural fit, and risks. Assign alternatives independently when useful. |
| [`test_runner`](../../.codex/agents/test_runner.toml) | During validation or CI triage, when a check or investigation can run independently of ongoing edits. | Provide the check and target from the [development guide](../development.md) or CI definition. Ask for the command, environment, exit status, and relevant diagnostics. Report portable checks, Windows-target checks, and hardware verification separately. |
| [`test_doc_worker`](../../.codex/agents/test_doc_worker.toml) | After implementing behavior, when the expected results are clear and tests or feature documentation still need updates. | Assign specific unit test files alongside the Rust code, integration tests in `tests/`, or feature documentation. Follow the [documentation index](../index.md#writing-and-reviewing-documentation) for language and ownership. |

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
