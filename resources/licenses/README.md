# Distribution notice evidence

`dependencies.csv` records the reviewed Windows x64 normal Cargo dependency graph, including procedural macros. Each row pins the registry source, archive SHA-256, license expression and paths to notice evidence. This is the distribution review baseline.

`source-credits.csv` identifies additional copyright lines in those same verified Cargo archives. The generator also reproduces supplemental license blocks and notices from the pinned sources.

`upstream/` contains the license texts published at the exact revisions listed in the notice generator. The generator checks their byte hashes and compares dependency revisions with the Cargo archive metadata. Keep these upstream files byte-for-byte when updating them. [Notice generator](../../scripts/New-PlaybackEvidence.ps1)

The generated review includes the project MIT license, dependency and font licenses, generated binding notices, Rust standard-library notices and the Opus C and header notices. Opus patent terms apply separately. Microsoft runtime and driver redistribution, build eligibility and final linked inputs require a separate release decision. [Project license](../../LICENSE) · [Opus licensing](https://opus-codec.org/license/) · [Review procedure](../../docs/security.md#distribution-notice-review)

The standard Windows release generates notices for the default playback graph using this reviewed inventory. Review the final linker inputs during [release acceptance](../../docs/release.md#distribution-and-hardware-checks).
