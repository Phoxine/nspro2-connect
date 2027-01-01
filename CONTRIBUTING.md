# Contributing to NSPro2 Connect

Use a bug report for reproducible problems or a feature request to describe a use case. Check the [feature backlog](docs/feature-backlog.md) for related proposals. For suspected vulnerabilities, follow the [security policy](SECURITY.md) before sharing details.

## Build and test

For Windows 11 x64, install the pinned Rust toolchain, MSVC build tools and Windows SDK described in the [development guide](docs/development.md#windows-setup-and-preflight). The default build includes headphone playback and needs CMake and a C compiler. Use `cargo build --locked --no-default-features` to omit playback. Run these commands from the workspace root.

```sh
cargo build --locked
cargo test --locked -p nspro2-core
cargo run --locked -- --version
```

Core tests require no hardware. Use Simulation to check the interface without a controller. For hardware changes, follow the relevant [Windows checks](docs/testing.md). Review [driver preparation](docs/driver-setup.md) before testing Game bridge.

## Submit a change

1. External contributors can fork the repository, clone their fork and add the project as an upstream remote. Fetch the latest upstream `main` and create a separate worktree for the change. For example, from the fork checkout run the following.

   ```sh
   git remote add upstream https://github.com/Phoxine/nspro2-connect.git
   git fetch upstream
   git worktree add --no-track -b fix/input ../nspro2-connect-worktrees/fix-input upstream/main
   cd ../nspro2-connect-worktrees/fix-input
   ```

   Add the remote only once. For branches in the project repository, follow [GitHub Flow](docs/development.md#github-flow).
2. Keep changes focused. Respect the [architecture boundaries](ARCHITECTURE.md#architectural-boundaries), add regression tests and update the relevant documentation. Document safety assumptions around Windows APIs and driver callbacks.
3. Inspect the diff and staged files. Exclude private captures, identifiers, local paths, credentials and third-party binaries. Run `sh scripts/check.sh` in Git Bash before pushing, or let the [pre-push hook](docs/development.md#cargo-checks) run it once.
4. Push the task branch to your fork or the project and open a pull request against `Phoxine/nspro2-connect:main`. Describe the behavior change and separate automated results, Windows builds and hardware tests. Identify anything you could not run.
5. Address review feedback and keep the branch current. Both **Windows x64** and **Dependency audit** must pass. External contributions require maintainer approval of the latest changes.
