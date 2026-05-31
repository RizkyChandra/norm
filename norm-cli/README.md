# norm-cli

AI-friendly process memory scanner CLI.

## Commands

| Command | Description |
|---------|-------------|
| `process list` | List all running processes |
| `process attach <pid>` | Select target process |
| `scan [--type] [--kind] <value>` | Initial memory scan |
| `refine <kind> [value]` | Narrow pool results |
| `pool` | Show scan results |
| `add <address> <name>` | Add entry to watch list |
| `list` | Show watched entries |
| `get <name>` | Read current value |
| `set <name> <value>` | Write value |
| `freeze <name>` | Toggle freeze |
| `save [path]` | Save work table |
| `load [path]` | Load work table |
| `clear` | Clear pool |
| `pointer <target>` | Find pointers to an address |
| `daemon` | Continuous refresh mode |
| `guide` | Print this reference |

## Scan Options

- `--type`: `i8`, `i16`, `i32`/`int`, `i64`, `u8`, `u16`, `u32`, `u64`, `f32`/`float`, `f64`/`double`
- `--kind`: `exact`, `unknown`, `between`, `gt`, `lt`, `ge`, `le`
- `--region`: `all`, `heap`, `stack`, `heapstack`

## Refine Kinds

`increased`, `decreased`, `changed`, `unchanged`, `exact`, `gt`, `lt`, `ge`, `le`, `between`

## Daemon Mode

Keeps norm running in the foreground, refreshing values every 50ms.
Emits JSON events on value changes. Freeze only works in daemon mode.

## Output

All commands output JSON. Errors go to stderr as JSON.

## State

Persisted to `.norm_state.json` in the current directory.
Includes attached PID, pool results, and work table.
