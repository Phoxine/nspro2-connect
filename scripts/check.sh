#!/bin/sh
set -eu

cd "$(dirname "$0")/.."

cargo fmt --all -- --check
cargo build --locked -p nspro2-core
cargo test --locked -p nspro2-core
cargo tree --locked -p nspro2-core --all-features

check_workspace() {
    echo "Checking workspace with ${*:-default features}"
    cargo clippy --locked --workspace --all-targets "$@" -- -D warnings
    cargo test --locked --workspace --all-targets "$@"
}

check_workspace --no-default-features
check_workspace --features audio-probe
check_workspace

cargo build --locked --workspace
cargo run --locked -- --version
