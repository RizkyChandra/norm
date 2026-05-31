# Architecture

## Crate Dependency

```
norm-cli        Binary — CLI frontend
    │
    └── norm-tui   Library + Binary — TUI frontend + scanning engine
         │
         ├── types      Core types (ValueType, ScanKind, PoolEntry, etc.)
         ├── mem        Memory scanning (parallel scan, refinement, pointer scan)
         ├── process    Process enumeration (/proc)
         └── config     TOML config management
```

## Module Overview

### `norm-tui::types`

All shared data structures:
- `ValueType` — enum for i8/i16/i32/i64/u8/u16/u32/u64/f32/f64
- `ScanKind` — exact, unknown, comparison, between, change, pointer scan
- `PoolEntry` / `WorkEntry` — scan results and watched entries
- `SaveEntry` / `SaveData` — persistence format
- UI state enums: `AppMode`, `FocusArea`, `RegionFilter`, `ScanWizardState`, `EditModalState`, `PatchState`, `HexViewerState`
- `UndoAction` — undo/redo stack entries

### `norm-tui::mem`

Memory I/O and scanning:
- `/proc/<pid>/maps` parsing (`MemoryRegion`)
- Byte/value conversion helpers
- `scan_first_parallel` — multi-threaded initial scan
- `scan_next` — single-threaded refinement
- `scan_pointer_parallel` — multi-threaded pointer scan
- `resolve_chain` — follow pointer chains

### `norm-tui::process`

Process discovery via `/proc/<pid>/stat`.

### `norm-tui::config`

TOML-based persistent settings.

### `norm-tui::app` (TUI only)

Main `App` struct (~1475 lines) with all state management, keyboard handling, scan workflow, freeze enforcement, undo/redo, and save/load.

### `norm-tui::ui` (TUI only)

Ratatui rendering: process list, pool/work panels, scan wizard, edit modal, hex viewer, help popup.

## Scan Pipeline

```
1. Choose process (process list / attach)
2. Choose scan parameters (value type, region, scan kind)
3. scan_first_parallel() → Pool (up to max_pool_entries)
4. Optionally: refine() → smaller Pool
5. Copy interesting entries to Work Table
6. Watch/modify/freeze values in real-time
```

## Memory Access

All memory reads/writes go through `/proc/<pid>/mem` using `std::os::unix::fs::FileExt` (`read_at` / `write_all_at`).

## Threading

Scans use a thread pool (capped by `thread_cap` config). Progress is reported via `SharedScanProgress` (atomic counters) and communicated back via MPSC channels.
