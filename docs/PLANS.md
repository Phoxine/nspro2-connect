# Execution Plans

Use a local plan for work that spans sessions, complex features with independently verifiable milestones, or major cross-component refactors. For a small change, a concise task description usually suffices.

Write plans in any language. Git ignores `docs/exec-plans/`, so keep individual plans and test logs local. This guide is tracked for contributors.

Place active plans in `docs/exec-plans/active/`. After acceptance, record results and open follow-ups, move the plan to `docs/exec-plans/completed/`, and update local references. Create those directories as needed.

## What to include

- **Goal and scope.** State the observable outcome, affected components, and relevant source, design, and hardware context.
- **Milestones.** Record changes and checks a contributor can carry out independently. Give each milestone a concrete result and the commands or manual steps needed to reproduce it.
- **Acceptance.** Identify which evidence comes from automated tests, Windows-target compilation, and Windows hardware. For BLE or audio feasibility, record the OS, controller firmware, adapter, driver version, and evidence supporting the result.
- **Recovery.** Describe how to resume or undo partial work when changes affect persistent settings, drivers, or local files.
- **Progress and outcomes.** Update completed and pending checks, discoveries, decisions, and remaining work as milestones land.

## Sharing results

Summarize lasting decisions, findings, and reproducible verification steps in the relevant [public guide](index.md). Remove personal and device identifiers and machine-specific paths before publishing. Keep [raw evidence](security.md#local-evidence) local and avoid links to ignored files.

## Change scope

Group changes that need to land together and identify independent milestones that can be verified separately. Record their order and any validation dependencies.
