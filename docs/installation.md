# Installation

## Prerequisites

- Linux (uses `/proc/<pid>/mem` — Linux-specific)
- Rust toolchain (1.81+ recommended for edition 2021)

## Build from Source

```sh
git clone <repo-url> norm
cd norm
cargo build --release
```

The binaries are placed at:

- `target/release/norm` — CLI
- `target/release/norm-tui` — TUI

## Run Directly

```sh
cargo run --release -p norm-cli -- --help
cargo run --release -p norm-tui -- --help
```

## System Permissions

Reading/writing process memory requires appropriate permissions:

- Your own processes: no extra setup needed.
- Other users' processes: run with `sudo` or set `/proc/sys/kernel/yama/ptrace_scope` to `0`.

```sh
# Temporarily allow ptrace for any process
sudo sh -c 'echo 0 > /proc/sys/kernel/yama/ptrace_scope'
```

## Optional: Install to PATH

```sh
cargo install --path norm-cli
cargo install --path norm-tui
```
