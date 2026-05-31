# norm

**norm** is a process memory scanner and editor for Linux. It can find and modify values (health, ammo, scores, etc.) in running processes by reading and writing `/proc/<pid>/mem`.

It provides two interfaces:

- **norm-cli** — Scriptable CLI with JSON output, designed for AI agents and automation.
- **norm-tui** — Interactive terminal UI with keyboard-driven workflow.

## Repository

```
norm/
├── norm-cli/     CLI frontend
├── norm-tui/     TUI frontend + core library
└── docs/         Documentation
```

Both crates are in a single Git repository. `norm-cli` depends on `norm-tui` via a path dependency.

## Quick Start

```sh
# Build
cargo build --release

# TUI
./target/release/norm-tui --pid $(pgrep mygame)

# CLI
./target/release/norm process attach $(pgrep mygame)
./target/release/norm scan --type i32 exact 100
```

## Continue Reading

- [Installation](installation.md)
- [CLI Usage](cli-usage.md)
- [TUI Usage](tui-usage.md)
- [Configuration](configuration.md)
- [Architecture](architecture.md)
- [Contributing](contributing.md)
