# norm-tui

Terminal UI for process memory scanning, built with [Ratatui](https://ratatui.rs).

## Features

- Process selection with live refresh
- Initial scan with value type, region, and scan kind selection
- Refinement scans (increased, decreased, changed, unchanged, exact, compare, between)
- Work table with live value display
- Value editing and freezing
- Pointer chain resolution
- Hex viewer and byte patcher
- Undo/redo (100-deep stack)
- Save/load work table
- Configurable layout and threading

## Key Bindings

| Key | Context | Action |
|-----|---------|--------|
| `Tab` | Any | Switch focus (pool/work) |
| `Enter` | Process select | Attach to process |
| `Enter` | Main | Open scan wizard |
| `Esc` | Any | Cancel / go back |
| `Delete` | Main | Remove entry |
| `e` | Main | Edit selected entry |
| `f` | Main | Toggle freeze |
| `g` | Main | Copy pool entry to work table |
| `F5` | Main | Force refresh pool |
| `Ctrl+S` | Main | Save work table |
| `Ctrl+L` | Main | Load work table |
| `Ctrl+Z` | Main | Undo |
| `Ctrl+Y` | Main | Redo |
| `Ctrl+P` | Main | Open hex patcher |
| `?` | Main | Toggle help |
| `q` / `Ctrl+C` | Any | Quit |

## Configuration

Stored as TOML at `$XDG_CONFIG_HOME/memscan/config.toml`.

```toml
default_value_type = "i32"
pool_page_size = 25
max_pool_entries = 500000
max_work_entries = 1000
auto_refresh_interval = 2.0
split_ratio = 60
thread_cap = 8
```
