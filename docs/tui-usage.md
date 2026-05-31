# TUI Usage

```
norm-tui [--pid <pid> | --name <name>]
```

## Starting

| Command | Behavior |
|---------|----------|
| `norm-tui` | Start at process selection screen |
| `norm-tui --pid 1234` | Auto-attach to PID 1234 |
| `norm-tui --name mygame` | Auto-attach to first matching process |

## Screens

### Process Selection

Lists all running processes. Navigate with arrow keys, press `Enter` to attach.
Process list refreshes every 2 seconds.

### Main Screen

Split into two panels:
- **Pool** (left) — scan results
- **Work Table** (right) — watched entries with live values

Tab switches focus between panels.

### Scan Wizard

Press `Enter` in main mode to start a new scan. Steps:
1. Select value type
2. Select region filter
3. Select scan kind
4. Enter value(s)

### Edit Modal

Press `e` on a work entry to edit its name, address, value type, description, or pointer chain.

### Hex Viewer / Byte Patcher

Press `Ctrl+P` on a work entry to open the hex patcher. Edit bytes directly and toggle the patch.

### Help Popup

Press `?` to toggle the help overlay.

## Key Bindings

### Global
| Key | Action |
|-----|--------|
| `Tab` | Cycle focus |
| `q` / `Ctrl+C` | Quit |

### Process Selection
| Key | Action |
|-----|--------|
| `Up`/`Down` | Navigate list |
| `Enter` | Attach to process |
| `/` | Filter by name |
| `Esc` | Quit |

### Main Mode
| Key | Action |
|-----|--------|
| `Up`/`Down` | Navigate entries |
| `Enter` | Open scan wizard |
| `Delete` | Remove entry |
| `e` | Edit entry |
| `f` | Toggle freeze |
| `g` | Copy from pool to work |
| `F5` | Force refresh pool |
| `Ctrl+S` | Save work table |
| `Ctrl+L` | Load work table |
| `Ctrl+Z` | Undo |
| `Ctrl+Y` | Redo |
| `Ctrl+P` | Open hex patcher |
| `?` | Toggle help |
