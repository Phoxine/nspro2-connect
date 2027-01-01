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

## Coordinating parallel plans

Use a local coordination plan when parallel changes share files, depend on one another, or need a specific merge order. Independent changes can keep separate plans. Keep the coordination plan and its linked plans together in one checkout. Git ignores these files, so tell contributors where to find them.

1. **Assign ownership.** Link each plan and record its owner, worktree, branch, base commit, dependencies, and merge order. Give each shared file, including contributor guides, one editor. Have that editor apply each update in the worktree for the change it describes.
2. **Track handoffs.** Record the current commit, outstanding edits, PR link when available, validation results, blockers, and who owns the next step. Track implementation, review, CI, merge, and post-merge acceptance separately. When resuming, verify the recorded state against the worktrees and current PRs.
3. **Review and integrate.** Review each change with its documentation, then check how the changes interact. Follow the [review and merge policy](codex/workflows.md#pull-request-review). After a prerequisite merges, sync dependent branches with the updated base and repeat affected checks and reviews before merging them.
4. **Archive together.** For a linked set, record each plan's acceptance as it happens. Once all plans are accepted, move the set to `docs/exec-plans/completed/` together and verify the local links.

## Sharing results

Summarize lasting decisions, findings, and reproducible verification steps in the relevant [public guide](index.md). Remove personal and device identifiers and machine-specific paths before publishing. Keep [raw evidence](security.md#local-evidence) local and avoid links to ignored files.

## Change scope

Group changes that need to land together and identify independent milestones that can be verified separately. Record their order and any validation dependencies.
