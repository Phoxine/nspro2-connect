---
name: validate-subagent
description: Validate registration, runtime dispatch, and role-specific behavior for a new or changed Codex subagent.
---

# Validate subagents

1. Parse [project config](../../../.codex/config.toml) and the referenced role files. Confirm each description, relative path, sandbox mode, reasoning effort, and role boundary. Where available, inspect the active Codex effective configuration for the intended checkout.
2. When authorized and available, explicitly dispatch the role with a small representative task and observe its identity, start, completion, and result. Use an isolated fixture for write-capable roles. Keep tests independent of live hardware unless the Windows host and device are part of the authorized validation.
3. Check the actual scope of reads, edits, or commands against the role contract. Record what was verified and which runtime checks could not run. A parsed configuration alone establishes only structural validity.

For an app-server client, use the installed protocol schema to inspect effective configuration and child activity. Follow the normal permission boundaries for any subprocess or external execution.
