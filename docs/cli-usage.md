# CLI Usage

```
norm <command> [options]
```

All output is JSON. Errors are written to stderr as `{"error": "..."}`.

## Commands

### `process list`

List all running processes. Returns an array of `{pid, name}` objects.

### `process attach <pid>`

Select a target process. Saves the PID to `.norm_state.json`.

### `scan [--type] [--kind] <value>`

Perform an initial memory scan on the attached process.

**Options:**
- `--type`: `i8`, `i16`, `i32`/`int`, `i64`, `u8`, `u16`, `u32`, `u64`, `f32`/`float`, `f64`/`double` (default: `i32`)
- `--kind`: `exact` (default), `unknown`, `between`, `gt`, `lt`, `ge`, `le`
- `--max <val>`: second value for `between`
- `--region`: `all` (default), `heap`, `stack`, `heapstack`

**Examples:**
```sh
norm scan --type i32 exact 100
norm scan --type f32 unknown
norm scan --type i32 between 50 --max 200
norm scan --type i32 exact 100 --region heap
```

### `refine <kind> [value]`

Narrow the existing pool to entries matching a new criterion.

**Kinds:** `increased`, `decreased`, `changed`, `unchanged`, `exact`, `gt`, `lt`, `ge`, `le`, `between`

**Examples:**
```sh
norm refine decreased
norm refine exact 50
norm refine between 10 --max 20
```

### `pool`

Show all entries in the current scan result pool.

### `add <address> <name>`

Add an entry to the work table (watch list).

**Options:**
- `--type`: value type (default: `i32`)
- `--freeze`: freeze this value immediately
- `-P/--pointer <chain>`: pointer chain, e.g. `"0x5555deadbeef->0x20 0x77771234->0x10"`

**Examples:**
```sh
norm add 0x7f123456 health
norm add 0x7f123456 ammo --type i32 --freeze
norm add 0x5555deadbeef health -P "0x5555deadbeef->0x20 0x77771234->0x10"
```

### `list`

Show all entries in the work table.

### `get <name>`

Read the current value of a watched entry from the process.

### `set <name> <value>`

Write a new value to a watched entry in the process.

### `freeze <name>`

Toggle freeze on/off for a watched entry (requires `daemon`).

### `save [path]`

Save the work table to a JSON file (default: `norm_work.json`).

### `load [path]`

Load a work table from a JSON file.

### `clear`

Clear all entries from the scan result pool.

### `pointer <target_addr> [--range]`

Find pointers to a target address in the process.

- `target_addr`: hex address (e.g. `0x7f123456`)
- `--range`: search range in bytes (default: `4096`)

### `daemon`

Run continuously in the foreground. Refreshes all watched values every 50ms and emits JSON events:

```json
{"event":"value_changed","name":"health","from":"100","to":"50"}
```

Freeze enforcement only works while the daemon is running.

### `guide`

Print the built-in reference guide.

## State Persistence

State is automatically saved to `.norm_state.json` in the current working directory. This includes:

- Attached PID
- Scan result pool
- Work table entries

## Workflow Example

```sh
# 1. Find the target process
norm process list

# 2. Attach
norm process attach 1234

# 3. Initial scan
norm scan --type i32 exact 100

# 4. Let the value change, then refine
norm refine decreased

# 5. Add likely address to work table
norm add 0x7f123456 health

# 6. Read it
norm get health

# 7. Freeze it and start daemon
norm freeze health
norm daemon
```
