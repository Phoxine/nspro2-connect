---
name: fix-issue
description: Investigate and fix a reported NSPro2 Connect issue, including CI failure triage or a reproducible Windows controller problem.
---

# Fix an issue

1. Identify the expected behavior and the smallest reproducible failure. For a Windows hardware report, capture relevant controller, OS, Bluetooth adapter, driver, app and Steam versions. For a failed check, start with [CI failure diagnosis](references/ci-failure-diagnosis.md).
2. Follow the affected path in the [architecture guide](../../../ARCHITECTURE.md). Determine the first failing boundary, such as GATT transport, protocol parsing, mapping, Windows output, configuration, or the game.
3. Preserve or add a focused regression check when feasible. Use sanitized report fixtures for parser and mapper failures, and record exact manual steps for failures tied to physical hardware.
4. Correct the cause without weakening existing validation. Run the original repro and applicable checks, review the diff, and report what was verified and which hardware behavior remains to be checked.
