---
name: document-feature
description: Create or update maintained documentation for changes to desktop features, hardware protocols, design, or development workflows.
---

# Document a feature

Read the affected documents and update the existing section that owns the behavior. See [documentation guidance](../../../docs/index.md#writing-and-reviewing-documentation).

- For GUI or mapping changes, describe what the user can do, defaults, prerequisites, persistence, and observable error or disconnect behavior.
- For protocol changes, document the confirmed transport, message direction, input lengths or fields, timing or ordering constraints, and the fixture or hardware result supporting the description.
- For Windows integration or audio changes, record relevant driver and OS assumptions, privilege requirements, and where the integration was verified. Mark open design and research questions.
- Update the [architecture](../../../ARCHITECTURE.md) for boundary changes and the [development guide](../../../docs/development.md) for setup or validation changes. Add a focused reference only if it has a clear owning topic. Link it from the relevant document.
