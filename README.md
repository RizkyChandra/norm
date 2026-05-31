# norm

Process memory scanner and editor for Linux.

## Repository Structure

```
norm/
├── norm-cli/    CLI frontend (clap + JSON output)
├── norm-tui/    TUI frontend (ratatui + crossterm) + scanning library
└── docs/        Wiki-style documentation
```

- `norm-tui` is the core library (scanning logic, types, config) and a standalone TUI application.
- `norm-cli` depends on `norm-tui` and provides a scriptable CLI with JSON output.

## Build

```sh
# Build both crates
cargo build --release

# Run the CLI
./target/release/norm --help

# Run the TUI
./target/release/norm-tui
```

## Quick Start

### CLI

```sh
norm process list
norm process attach 1234
norm scan --type i32 exact 100
norm add 0x7f123456 health
norm get health
norm daemon
```

### TUI

```sh
norm-tui --pid 1234
```

## Documentation

See [docs/](/docs/home.md) for full documentation.
