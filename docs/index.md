# NSPro2 Connect Documentation

## User guides

[English](user-guide/README.md) · [繁體中文](user-guide/README.zh-Hant.md) · [简体中文](user-guide/README.zh-Hans.md) · [日本語](user-guide/README.ja.md) · [한국어](user-guide/README.ko.md)

## Development and collaboration

- [Contributing](../CONTRIBUTING.md) explains how to build, test and submit a pull request.
- [Security policy](../SECURITY.md) covers supported versions and private vulnerability reports.
- [Changelog](../CHANGELOG.md) records changes and known limitations for the next release.
- [Post-MVP feature backlog](feature-backlog.md) tracks feature status, research findings and open questions.
- [Architecture](../ARCHITECTURE.md) covers components, data flow, and module boundaries.
- [Development and validation](development.md) covers Windows setup, build commands, and Cargo checks.
- [Testing on Windows](testing.md) covers GUI, gameplay, playback, and performance checks.
- [Driver setup](driver-setup.md) covers WinUHid prerequisites, SDK hashes, and rollback.
- [Security and evidence](security.md) covers local test data and distribution notices.
- [Third-party security verification](security.md#third-party-security-verification) describes how to evaluate external code and data before adoption.
- [Execution plan guide](PLANS.md) explains how to plan work across sessions. Individual plans and test logs stay local.
- The [Codex workflow guide](codex/workflows.md) describes project roles, skills, and command rules.

## Research

- [Controller input over BLE](research/ble-protocol.md) documents discovery, reports, button mappings, and rumble.
- [Headphone output over BLE](research/headphone-audio.md) describes the audio transport, Windows experiments, and playback checks.
- [WinUHid controller modes](research/winuhid-controller-modes.md) compares virtual controller options.
- [Steam Input and SDL3](research/steam-sdl.md) examines driver alternatives and USB/IP bridges.
- [InputInjector feasibility](research/input-injector.md) records the findings of an earlier Windows input study.

## Writing and reviewing documentation

Provide illustrated user guides in English, Traditional Chinese, Simplified Chinese, Japanese, and Korean. Link all five versions and match screenshots to each language.

Use English for the feature backlog, architecture, development, research, Codex workflows, and contributor documentation, including the changelog, security guidance, issue and pull request templates, AGENTS.md, and skills. Local execution plans may use any language.

Describe component contracts in the architecture guide. Mark proposals and unverified hardware capabilities explicitly. For technical findings, include reproducible steps or link to public tests. Summarize relevant results in public documents and keep raw measurements and local notes out of Git.

Prefer unversioned upstream links for general guidance. Cite a specific version or revision for claims that depend on it. Link new documents from this index or their owning guide and verify relative links after moving files.
