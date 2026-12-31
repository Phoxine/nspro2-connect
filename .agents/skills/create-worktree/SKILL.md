---
name: create-worktree
description: Start an independent NSPro2 Connect change in a Git worktree or select a checkout for dependent work. Skip read-only requests.
---

# Create a task worktree

Follow [GitHub Flow](../../../docs/development.md#github-flow). Inspect the repository root, remotes, branch, status including untracked files, and `git worktree list --porcelain`. Keep follow-up edits for the same task in its verified worktree. Preserve all other checkouts and staged changes.

Fetch the verified origin. If the remote has no main branch yet, follow the [initial preparation policy](../../../AGENTS.md#git-workflow). Distinguish an empty remote from a failed fetch. For work that depends on unpublished changes, establish the intended base with the user before moving or copying work.

For an independent task, choose a permitted branch prefix and a short task slug. Create the checkout in `nspro2-connect-worktrees/<task-slug>/` alongside the primary checkout. Identify the actual primary checkout and use an absolute destination, including when starting in another task worktree. Use only the task slug for the directory name. For example, `fix/connection-diagnostics` uses `nspro2-connect-worktrees/connection-diagnostics/`.

Check for collisions with local and remote branches and with the destination directory. Use the development guide's `git worktree add --no-track -b` example with a fresh path and branch. Never reset an existing branch or overwrite a directory. Pass names as separate arguments.

Move existing worktrees only when requested. Verify the source and destination, stop programs running from the checkout if needed, and use `git worktree move` to preserve local edits and generated files.

Verify the new root, branch, clean status and starting commit against the fetched base. Run edits and validation there. Report the path and branch. Leave publication to the [PR workflow](../create-pr/SKILL.md).
