use std::path::PathBuf;
use clap::{Parser, Subcommand};
use norm_tui::types::{self, *};
use norm_tui::mem;
use norm_tui::process;

#[derive(Parser)]
#[command(name = "norm", about = "AI-friendly memory scanner CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// List running processes
    Process {
        #[command(subcommand)]
        action: ProcessAction,
    },
    /// First scan
    Scan {
        /// Value type: i32, i64, u32, u64, f32, f64
        #[arg(short, long, default_value = "i32")]
        r#type: String,
        /// Scan kind: exact, unknown, gt, lt, ge, le, between
        #[arg(short, long, default_value = "exact")]
        kind: String,
        /// Value(s) to scan for. For between: "min max"
        value: String,
        /// Optional second value for "between"
        #[arg(short, long)]
        max: Option<String>,
        /// Region filter: all, heap, stack, heapstack
        #[arg(long, default_value = "all")]
        region: String,
    },
    /// Refinement scan on current pool
    Refine {
        /// Refinement type: increased, decreased, changed, unchanged, exact, gt, lt, ge, le, between
        kind: String,
        /// Value for filters that need one
        value: Option<String>,
        /// Second value for "between"
        #[arg(short, long)]
        max: Option<String>,
    },
    /// Add entry to work table
    Add {
        /// Address (hex, e.g. 0x7f123400)
        address: String,
        /// Entry name
        name: String,
        /// Value type
        #[arg(short, long, default_value = "i32")]
        r#type: String,
        /// Description
        #[arg(short, long)]
        description: Option<String>,
        /// Freeze this value
        #[arg(short, long)]
        freeze: bool,
        /// Pointer chain: "addr->off addr2->off2"
        #[arg(short = 'P', long)]
        pointer: Option<String>,
    },
    /// List pool entries
    Pool,
    /// List work table entries
    List,
    /// Get current value of an entry
    Get {
        name: String,
    },
    /// Set value of an entry
    Set {
        name: String,
        value: String,
    },
    /// Toggle freeze on an entry
    Freeze {
        name: String,
    },
    /// Save work table to file
    Save {
        path: Option<String>,
    },
    /// Load work table from file
    Load {
        path: Option<String>,
    },
    /// Clear pool
    Clear,
    /// Print this guide (for AI consumption)
    Guide,
    /// Run continuously (required for freeze to work)
    Daemon,
    /// Pointer scan from an address
    Pointer {
        /// Target address (hex)
        target: String,
        /// Search range (decimal)
        #[arg(short, long, default_value = "4096")]
        range: usize,
    },
}

#[derive(Subcommand)]
enum ProcessAction {
    /// List all processes
    List,
    /// Attach to a PID for subsequent commands
    #[command(name = "attach")]
    Attach {
        pid: i32,
    },
}

fn state_path() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(".norm_state.json")
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct CliState {
    pid: Option<i32>,
    process_name: Option<String>,
    pool: Vec<PoolEntry>,
    work_table: Vec<WorkEntry>,
}

fn load_state() -> CliState {
    let p = state_path();
    std::fs::read_to_string(&p).ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(state: &CliState) {
    let p = state_path();
    if let Some(parent) = p.parent() { let _ = std::fs::create_dir_all(parent); }
    if let Ok(s) = serde_json::to_string_pretty(state) { let _ = std::fs::write(&p, &s); }
}

fn get_pid(state: &CliState) -> Result<i32, String> {
    state.pid.ok_or_else(|| "No process attached. Use `norm process attach <pid>` first.".to_string())
}

fn json_out<T: serde::Serialize>(val: &T) {
    println!("{}", serde_json::to_string_pretty(val).unwrap());
}

fn main() -> Result<(), String> {
    let cli = Cli::parse();
    let mut state = load_state();
    let result = match &cli.command {
        Commands::Process { action } => match action {
            ProcessAction::List => {
                match process::list_processes() {
                    Ok(procs) => { json_out(&procs); Ok(()) },
                    Err(e) => Err(format!("Failed to list processes: {}", e)),
                }
            },
            ProcessAction::Attach { pid } => {
                match process::list_processes() {
                    Ok(procs) => {
                        if let Some(proc) = procs.iter().find(|p| p.pid == *pid) {
                            state.pid = Some(proc.pid);
                            state.process_name = Some(proc.name.clone());
                            save_state(&state);
                            json_out(&serde_json::json!({"ok": true, "pid": proc.pid, "name": proc.name}));
                            Ok(())
                        } else {
                            Err(format!("PID {} not found", pid))
                        }
                    },
                    Err(e) => Err(format!("Cannot list processes: {}", e)),
                }
            },
        },
        Commands::Scan { r#type, kind, value, max, region } => {
            let pid = get_pid(&state)?;
            let vt = parse_value_type(r#type).unwrap_or(ValueType::I32);
            let is_unknown = kind == "unknown";
            let val1: f64 = value.parse().unwrap_or(0.0);
            let val2: f64 = max.as_deref().and_then(|s| s.parse().ok()).unwrap_or(val1);

            let filter = match kind.as_str() {
                "exact" => {
                    let raw = mem::numeric_to_bytes(val1, vt);
                    ScanKind::Exact { value_type: vt, value: val1, raw_bytes: raw }
                },
                "unknown" => ScanKind::Unknown { value_type: vt },
                "between" => ScanKind::Between { value_type: vt, min: val1, max: val2 },
                "gt" | "greater" => ScanKind::Compare { op: CompareOp::Gt, value_type: vt, value: val1 },
                "lt" | "less" => ScanKind::Compare { op: CompareOp::Lt, value_type: vt, value: val1 },
                "ge" | "gte" => ScanKind::Compare { op: CompareOp::Ge, value_type: vt, value: val1 },
                "le" | "lte" => ScanKind::Compare { op: CompareOp::Le, value_type: vt, value: val1 },
                _ => return Err(format!("Unknown scan kind: {}", kind)),
            };

            let region_filter = match region.as_str() {
                "all" => RegionFilter::AllWritable,
                "heap" => RegionFilter::HeapAnon,
                "stack" => RegionFilter::Stack,
                "heapstack" => RegionFilter::HeapStack,
                _ => RegionFilter::AllWritable,
            };

            let (tx, rx) = std::sync::mpsc::channel();
            let placeholder = std::sync::Arc::new(SharedScanProgress::new(0));
            if is_unknown || kind != "exact" && kind != "between" && kind != "gt" && kind != "lt" && kind != "ge" && kind != "le" {
                let placeholder = std::sync::Arc::new(SharedScanProgress::new(0));
                let (stx, srx) = std::sync::mpsc::channel();
                std::thread::spawn(move || { mem::scan_first_parallel(pid, filter, region_filter, stx, placeholder); });
                match srx.recv_timeout(std::time::Duration::from_secs(60)) {
                    Ok(ScanProgress::Complete { entries, .. }) => { state.pool = entries; },
                    Ok(ScanProgress::Error(e)) => { return Err(e); },
                    _ => { return Err("Scan timed out".to_string()); },
                }
            } else {
                std::thread::spawn(move || { mem::scan_first_parallel(pid, filter, region_filter, tx, placeholder); });
                // Wait for complete
                let mut pool = Vec::new();
                while let Ok(prog) = rx.recv_timeout(std::time::Duration::from_secs(60)) {
                    match prog {
                        ScanProgress::Complete { entries, .. } => { pool = entries; break; },
                        ScanProgress::Error(e) => { return Err(e); },
                        _ => {},
                    }
                }
                state.pool = pool;
            };

            save_state(&state);
            json_out(&state.pool);
            Ok(())
        },
        Commands::Refine { kind, value, max } => {
            let pid = get_pid(&state)?;
            if state.pool.is_empty() { return Err("Pool is empty. Run a scan first.".to_string()); }

            let vt = ValueType::I32;
            let val1: f64 = value.as_deref().and_then(|s| s.parse().ok()).unwrap_or(0.0);
            let val2: f64 = max.as_deref().and_then(|s| s.parse().ok()).unwrap_or(val1);

            let filter = match kind.as_str() {
                "increased" => ScanKind::Change { change: ChangeType::Increased },
                "decreased" => ScanKind::Change { change: ChangeType::Decreased },
                "changed" => ScanKind::Change { change: ChangeType::Changed },
                "unchanged" => ScanKind::Change { change: ChangeType::Unchanged },
                "exact" => ScanKind::Exact { value_type: vt, value: val1, raw_bytes: mem::numeric_to_bytes(val1, vt) },
                "between" => ScanKind::Between { value_type: vt, min: val1, max: val2 },
                "gt" => ScanKind::Compare { op: CompareOp::Gt, value_type: vt, value: val1 },
                "lt" => ScanKind::Compare { op: CompareOp::Lt, value_type: vt, value: val1 },
                "ge" => ScanKind::Compare { op: CompareOp::Ge, value_type: vt, value: val1 },
                "le" => ScanKind::Compare { op: CompareOp::Le, value_type: vt, value: val1 },
                _ => return Err(format!("Unknown refine kind: {}", kind)),
            };

            let entries = state.pool.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || { mem::scan_next(pid, entries, filter, tx); });

            match rx.recv_timeout(std::time::Duration::from_secs(60)) {
                Ok(ScanProgress::Complete { entries, .. }) => { state.pool = entries; },
                Ok(ScanProgress::Error(e)) => { return Err(e); },
                _ => { return Err("Refine timed out".to_string()); },
            }

            save_state(&state);
            json_out(&state.pool);
            Ok(())
        },
        Commands::Pool => {
            json_out(&state.pool);
            Ok(())
        },
        Commands::Add { address, name, r#type, description, freeze, pointer } => {
            let addr = usize::from_str_radix(address.trim_start_matches("0x"), 16)
                .map_err(|_| format!("Invalid address: {}", address))?;
            let vt = parse_value_type(r#type).unwrap_or(ValueType::I32);
            let desc = description.clone().unwrap_or_default();
                let offsets = if let Some(p) = pointer {
                p.split_whitespace().map(|part| {
                    part.split("->").nth(1).and_then(|o| o.parse().ok()).unwrap_or(0)
                }).collect()
            } else { vec![] };

            let size = std::cmp::max(1, vt.size());
            let entry = WorkEntry {
                name: name.clone(),
                description: desc,
                address: addr,
                value_type: vt,
                frozen: *freeze,
                freeze_value: vec![0u8; size],
                current_bytes: vec![0u8; size],
                prev_bytes: vec![0u8; size],
                group: String::new(),
                row_color: RowColor::Default,
                pointer_chain_offsets: offsets,
            };
            state.work_table.push(entry.clone());
            save_state(&state);
            json_out(&serde_json::json!({"ok": true, "name": name, "address": address}));
            Ok(())
        },
        Commands::List => {
            json_out(&state.work_table);
            Ok(())
        },
        Commands::Get { name } => {
            let entry = state.work_table.iter().find(|e| e.name == *name)
                .ok_or_else(|| format!("Entry '{}' not found", name))?;
            let pid = get_pid(&state)?;
            let read_addr = if entry.pointer_chain_offsets.is_empty() {
                entry.address
            } else {
                mem::resolve_chain(pid, entry.address, &entry.pointer_chain_offsets).unwrap_or(entry.address)
            };
            let mut buf = vec![0u8; std::cmp::max(1, entry.value_type.size())];
            if let Ok(f) = std::fs::File::open(format!("/proc/{}/mem", pid)) {
                use std::os::unix::fs::FileExt;
                let _ = f.read_at(&mut buf, read_addr as u64);
            }
            let val = mem::format_value(&buf, entry.value_type);
            json_out(&serde_json::json!({"name": name, "value": val, "address": format!("0x{:X}", read_addr)}));
            Ok(())
        },
        Commands::Set { name, value } => {
            let idx = state.work_table.iter().position(|e| e.name == *name)
                .ok_or_else(|| format!("Entry '{}' not found", name))?;
            let pid = get_pid(&state)?;
            let vt = state.work_table[idx].value_type;
            let write_addr = if state.work_table[idx].pointer_chain_offsets.is_empty() {
                state.work_table[idx].address
            } else {
                mem::resolve_chain(pid, state.work_table[idx].address, &state.work_table[idx].pointer_chain_offsets).unwrap_or(state.work_table[idx].address)
            };
            let bytes = mem::numeric_to_bytes(value.parse::<f64>().unwrap_or(0.0), vt);
            if let Ok(f) = std::fs::File::options().read(true).write(true).open(format!("/proc/{}/mem", pid)) {
                use std::os::unix::fs::FileExt;
                let _ = f.write_all_at(&bytes, write_addr as u64);
            }
            state.work_table[idx].current_bytes = bytes.clone();
            state.work_table[idx].freeze_value = bytes;
            save_state(&state);
            json_out(&serde_json::json!({"ok": true, "name": name, "value": value}));
            Ok(())
        },
        Commands::Freeze { name } => {
            let idx = state.work_table.iter().position(|e| e.name == *name)
                .ok_or_else(|| format!("Entry '{}' not found", name))?;
            state.work_table[idx].frozen = !state.work_table[idx].frozen;
            save_state(&state);
            json_out(&serde_json::json!({"ok": true, "name": name, "frozen": state.work_table[idx].frozen}));
            Ok(())
        },
        Commands::Save { path } => {
            let p = path.clone().unwrap_or_else(|| "norm_work.json".to_string());
            let save = SaveData {
                pid: state.pid.unwrap_or(0),
                process_name: state.process_name.clone().unwrap_or_default(),
                entries: state.work_table.iter().map(|e| SaveEntry {
                    name: e.name.clone(),
                    description: e.description.clone(),
                    address: format!("0x{:X}", e.address),
                    value_type: e.value_type.to_string(),
                    frozen: e.frozen,
                    freeze_value: e.freeze_value.clone(),
                }).collect(),
            };
            if let Ok(s) = serde_json::to_string_pretty(&save) {
                let _ = std::fs::write(&p, &s);
            }
            json_out(&serde_json::json!({"ok": true, "path": p, "count": state.work_table.len()}));
            Ok(())
        },
        Commands::Load { path } => {
            let p = path.clone().unwrap_or_else(|| "norm_work.json".to_string());
            let content = std::fs::read_to_string(&p)
                .map_err(|_| format!("Cannot read {}", p))?;
            let save: types::SaveData = serde_json::from_str(&content)
                .map_err(|e| format!("Parse error: {}", e))?;
            state.work_table = save.entries.into_iter().map(|se| {
                let vt = mem::parse_value_type(&se.value_type).unwrap_or(ValueType::I32);
                let addr = usize::from_str_radix(se.address.trim_start_matches("0x"), 16).unwrap_or(0);
                let size = std::cmp::max(1, vt.size());
                WorkEntry {
                    name: se.name,
                    description: se.description,
                    address: addr,
                    value_type: vt,
                    frozen: se.frozen,
                    freeze_value: se.freeze_value,
                    current_bytes: vec![0u8; size],
                    prev_bytes: vec![0u8; size],
                    group: String::new(),
                    row_color: RowColor::Default,
                    pointer_chain_offsets: vec![],
                }
            }).collect();
            save_state(&state);
            json_out(&serde_json::json!({"ok": true, "path": p, "count": state.work_table.len()}));
            Ok(())
        },
        Commands::Clear => {
            state.pool.clear();
            save_state(&state);
            json_out(&serde_json::json!({"ok": true, "action": "pool cleared"}));
            Ok(())
        },
        Commands::Guide => {
            println!("{}", GUIDE_TEXT);
            Ok(())
        },
        Commands::Daemon => {
            let pid = get_pid(&state)?;
            println!("{{\"event\":\"daemon_started\",\"pid\":{}}}", pid);
            loop {
                // Refresh work table values
                let mut changed = Vec::new();
                for entry in &mut state.work_table {
                    let read_addr = if entry.pointer_chain_offsets.is_empty() {
                        entry.address
                    } else {
                        mem::resolve_chain(pid, entry.address, &entry.pointer_chain_offsets).unwrap_or(entry.address)
                    };
                    let mut buf = vec![0u8; std::cmp::max(1, entry.value_type.size())];
                    if let Ok(f) = std::fs::File::open(format!("/proc/{}/mem", pid)) {
                        use std::os::unix::fs::FileExt;
                        if let Ok(n) = f.read_at(&mut buf, read_addr as u64) {
                            buf.truncate(n);
                        }
                    }
                    if buf != entry.current_bytes {
                        let old_val = mem::format_value(&entry.current_bytes, entry.value_type);
                        entry.prev_bytes = entry.current_bytes.clone();
                        entry.current_bytes = buf;
                        let new_val = mem::format_value(&entry.current_bytes, entry.value_type);
                        changed.push((entry.name.clone(), old_val, new_val));
                    }
                }
                for (name, old, new) in &changed {
                    println!("{{\"event\":\"value_changed\",\"name\":\"{}\",\"from\":\"{}\",\"to\":\"{}\"}}", name, old, new);
                }

                // Apply freezes
                for entry in &state.work_table {
                    if entry.frozen && !entry.freeze_value.is_empty() {
                        let write_addr = if entry.pointer_chain_offsets.is_empty() {
                            entry.address
                        } else {
                            mem::resolve_chain(pid, entry.address, &entry.pointer_chain_offsets).unwrap_or(entry.address)
                        };
                        if let Ok(f) = std::fs::File::options().read(true).write(true).open(format!("/proc/{}/mem", pid)) {
                            use std::os::unix::fs::FileExt;
                            let _ = f.write_all_at(&entry.freeze_value, write_addr as u64);
                        }
                    }
                }

                // Save state periodically
                save_state(&state);

                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        },
        Commands::Pointer { target, range } => {
            let pid = get_pid(&state)?;
            let target_addr = usize::from_str_radix(target.trim_start_matches("0x"), 16)
                .map_err(|_| format!("Invalid address: {}", target))?;
            let filter = ScanKind::PointerScan { target: target_addr, range: *range };
            let (tx, rx) = std::sync::mpsc::channel();
            let placeholder = std::sync::Arc::new(SharedScanProgress::new(0));
            std::thread::spawn(move || { mem::scan_pointer_parallel(pid, filter, tx, placeholder); });
            match rx.recv_timeout(std::time::Duration::from_secs(60)) {
                Ok(ScanProgress::Complete { entries, .. }) => { state.pool = entries; },
                Ok(ScanProgress::Error(e)) => { return Err(e); },
                _ => { return Err("Pointer scan timed out".to_string()); },
            }
            save_state(&state);
            json_out(&state.pool);
            Ok(())
        },
    };

    if let Err(e) = result {
        eprintln!("{}", serde_json::to_string_pretty(&serde_json::json!({"error": e})).unwrap());
        std::process::exit(1);
    }
    Ok(())
}

const GUIDE_TEXT: &str = r#"norm-guide
========

OVERVIEW
  norm is a process memory scanner and editor for Linux.
  It helps AI agents find and modify values in running processes.

COMMANDS
  process list                   List all processes
  process attach <pid>           Select target process
  scan <type> <value> [--kind]   First memory scan
       --type i32|i64|u32|u64|f32|f64  (default: i32)
       --kind exact|unknown|between|gt|lt|ge|le  (default: exact)
       --max <val>               Second value for "between"
       --region all|heap|stack|heapstack  (default: all)
  refine <kind> [value]          Narrow pool results
       kind: increased|decreased|changed|unchanged|exact|gt|lt|between
  pool                           Show scan results (pool)
  add <addr> <name>              Add entry to watch list
       --type <type>             Value type (default: i32)
       -P <chain>                Pointer chain: "addr1->off addr2->off"
       --freeze                  Freeze this value immediately
  list                           Show watched entries
  get <name>                     Read current value from process
  set <name> <value>             Write value to process
  freeze <name>                  Toggle freeze on/off
  save [path]                    Save watched entries to file
  load [path]                    Load watched entries from file
  clear                          Clear pool results
  pointer <target> [--range]     Find pointers to an address
  daemon                         Keep running (required for freeze)
  guide                          Print this document

STORE STATE
  State is saved to .norm_state.json in the current directory.
  This includes the attached PID, pool results, and watched entries.

DAEMON
  The `daemon` command keeps norm running in the foreground.
  It refreshes values every 50ms and emits JSON events:
    {"event":"value_changed","name":"...","from":"...","to":"..."}
  Freeze only works while the daemon is running.
  Press Ctrl+C to stop the daemon.

EXAMPLES
  1. Find a health value:
     norm process attach 1234
     norm scan --type i32 exact 100
     norm refine decreased
     norm add 0x7f123450 health
     norm get health

  2. Freeze a value:
     norm add 0x7f123450 health --freeze
     norm daemon

  3. Pointer chain:
     norm add 0x5555deadbeef health -P "0x5555deadbeef->0x20 0x77771234->0x10"
INPUT/OUTPUT
  All commands output JSON. Errors go to stderr in JSON format.
"#;

fn parse_value_type(s: &str) -> Option<ValueType> {
    match s.to_lowercase().as_str() {
        "i8" => Some(ValueType::I8),
        "i16" => Some(ValueType::I16),
        "i32" | "int" => Some(ValueType::I32),
        "i64" => Some(ValueType::I64),
        "u8" => Some(ValueType::U8),
        "u16" => Some(ValueType::U16),
        "u32" => Some(ValueType::U32),
        "u64" => Some(ValueType::U64),
        "f32" | "float" => Some(ValueType::F32),
        "f64" | "double" => Some(ValueType::F64),
        _ => None,
    }
}
