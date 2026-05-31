use std::os::unix::fs::FileExt;
use std::sync::mpsc::{self, Receiver};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use crossterm::event::KeyCode;
use norm_tui::types::*;
use norm_tui::mem;
use norm_tui::config;

pub struct App {
    pub mode: AppMode,
    pub should_quit: bool,

    // Process selection
    pub processes: Vec<ProcessInfo>,
    pub process_filter: String,
    pub selected_process: Option<usize>,
    pub last_process_refresh: Instant,

    // Main state
    pub pid: Option<i32>,
    pub process_name: Option<String>,

    // Re-attach
    pub last_pid: Option<i32>,
    pub last_pname: Option<String>,

    // Pool
    pub pool: Vec<PoolEntry>,
    pub pool_page: usize,
    pub pool_page_size: usize,
    pub pool_selected: Option<usize>,
    pub pool_filter: String,
    pub pool_filter_active: bool,

    // Work table
    pub work_table: Vec<WorkEntry>,
    pub work_selected: Option<usize>,

    // Layout
    pub split_ratio: u8,

    // Help
    pub show_help: bool,

    // Focus
    pub focus: FocusArea,

    // Pool auto-refresh
    pub last_pool_refresh: Instant,

    // Scan wizard
    pub scan_wizard: ScanWizardState,
    pub scan_round: usize,
    pub last_scan_kind: Option<ScanKind>,
    pub last_is_first: bool,
    pub last_region_filter: RegionFilter,
    pub scanning: bool,
    pub scan_progress_pct: u8,
    pub scan_start_time: Instant,
    pub scan_handle: Option<JoinHandle<()>>,
    pub scan_cancel: Arc<AtomicBool>,
    pub scan_rx: Option<Receiver<ScanProgress>>,
    pub shared_progress: Option<Arc<SharedScanProgress>>,

    // Edit modal
    pub edit_modal: Option<EditModalState>,

    // Freeze tick
    pub freeze_tick: bool,

    // Process death detection
    pub read_fail_count: u32,
    pub process_dead: bool,

    // Hex viewer
    pub hex_viewer: Option<HexViewerState>,

    // Byte patcher
    pub patcher: Option<PatchState>,

    // Undo/Redo
    pub undo_stack: Vec<UndoAction>,
    pub redo_stack: Vec<UndoAction>,

    // Messages
    pub status_message: String,
    pub status_timer: Instant,
}

impl App {
    pub fn new() -> Self {
        let processes = process::list_processes().unwrap_or_default();
        App {
            mode: AppMode::ProcessSelect,
            should_quit: false,
            processes,
            process_filter: String::new(),
            selected_process: None,
            last_process_refresh: Instant::now(),

            pid: None,
            process_name: None,

            last_pid: None,
            last_pname: None,

            pool: Vec::new(),
            pool_filter: String::new(),
            pool_filter_active: false,
            pool_page: 0,
            pool_page_size: 25,
            pool_selected: None,

            work_table: Vec::new(),
            work_selected: None,

            focus: FocusArea::Pool,

            last_pool_refresh: Instant::now(),

            scan_wizard: ScanWizardState::new(),
            scan_round: 0,
            last_scan_kind: None,
            last_is_first: true,
            last_region_filter: RegionFilter::AllWritable,
            scanning: false,
            scan_progress_pct: 0,
            scan_handle: None,
            scan_start_time: Instant::now(),
            scan_cancel: Arc::new(AtomicBool::new(false)),
            scan_rx: None,
            shared_progress: None,

            edit_modal: None,

            split_ratio: 60,
            show_help: false,

            freeze_tick: false,
            read_fail_count: 0,
            process_dead: false,
            hex_viewer: None,
            patcher: None,

            undo_stack: Vec::new(),
            redo_stack: Vec::new(),

            status_message: "Ready. Press 's' to scan or 'q' to quit.".to_string(),
            status_timer: Instant::now(),
        }
    }

    pub fn with_config(cfg: &config::Config) -> Self {
        let mut app = Self::new();
        app.pool_page_size = cfg.pool_page_size;
        app.split_ratio = cfg.split_ratio;
        app
    }

    pub fn processes_filtered(&self) -> Vec<ProcessInfo> {
        process::filter_processes(&self.processes, &self.process_filter)
    }

    pub fn pool_filtered(&self) -> Vec<PoolEntry> {
        if self.pool_filter.is_empty() { return self.pool.clone(); }
        let flt = self.pool_filter.to_lowercase();
        self.pool.iter().filter(|e| {
            format!("0x{:X}", e.address).contains(&flt)
                || e.display_value.to_lowercase().contains(&flt)
                || e.context.to_lowercase().contains(&flt)
        }).cloned().collect()
    }

    pub fn pool_page_count(&self) -> usize {
        let filtered = self.pool_filtered();
        if filtered.is_empty() { 1 }
        else { filtered.len().div_ceil(self.pool_page_size) }
    }

    pub fn pool_page_entries(&self) -> Vec<PoolEntry> {
        let filtered = self.pool_filtered();
        if filtered.is_empty() {
            return vec![];
        }
        let start = self.pool_page * self.pool_page_size;
        let end = std::cmp::min(start + self.pool_page_size, filtered.len());
        if start >= filtered.len() {
            return vec![];
        }
        filtered[start..end].to_vec()
    }

    #[allow(dead_code)]
    pub fn export_pool(&mut self) {
        let mut csv = String::from("address,value,type,context\n");
        for e in &self.pool {
            csv.push_str(&format!("0x{:X},{},{},{}\n", e.address, e.display_value, e.value_type, e.context));
        }
        match std::fs::write("memscan_pool.csv", &csv) {
            Ok(_) => self.set_status(format!("Exported {} entries to memscan_pool.csv", self.pool.len())),
            Err(e) => self.set_status(format!("Export error: {}", e)),
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status_message = msg.into();
        self.status_timer = Instant::now();
    }

    pub fn cancel_scan(&mut self) {
        self.scan_cancel.store(true, Ordering::SeqCst);
        drop(self.scan_handle.take());
        self.scan_cancel = Arc::new(AtomicBool::new(false));
        self.scanning = false;
        self.shared_progress = None;
    }

    pub fn check_scan_progress(&mut self) {
        if !self.scanning {
            return;
        }

        // Poll shared progress from parallel scan
        if let Some(ref shared) = self.shared_progress {
            self.scan_progress_pct = shared.overall_pct();
            let total = shared.total_matches();
            let n = shared.thread_scanned.len();
            let elapsed = self.scan_start_time.elapsed().as_secs_f64();
            let eta = if self.scan_progress_pct > 0 {
                let remain = (100.0 - self.scan_progress_pct as f64) / self.scan_progress_pct as f64 * elapsed;
                format!("ETA {:.0}s", remain)
            } else { "ETA --".to_string() };
            self.set_status(format!("Scanning {} cores... {}% ({} matches) {}", n, self.scan_progress_pct, total, eta));
        }

        let mut msg: Option<String> = None;
        let rx = self.scan_rx.as_ref();

        if let Some(rx) = rx {
            while let Ok(progress) = rx.try_recv() {
                match progress {
                    ScanProgress::Started => {
                        self.scan_progress_pct = 0;
                    },
                    ScanProgress::Progress { pct, found, .. } => {
                        self.scan_progress_pct = pct;
                        msg = Some(format!("Scanning... {}% ({} matches)", pct, found));
                    },
                    ScanProgress::Complete { entries, elapsed } => {
                        self.shared_progress = None;
                        let count = entries.len();
                        self.pool = entries;
                        self.pool_page = 0;
                        self.pool_selected = None;
                        self.scanning = false;
                        self.scan_handle = None;
                        msg = Some(format!("{} results found in {:.2}s", count, elapsed.as_secs_f64()));
                    },
                    ScanProgress::ProgressShared(shared) => {
                        self.shared_progress = Some(shared);
                    },
                    ScanProgress::Capped(n) => {
                        msg = Some(format!("Capped at {} entries", n));
                    },
                    ScanProgress::Error(e) => {
                        self.shared_progress = None;
                        self.scanning = false;
                        self.scan_handle = None;
                        msg = Some(format!("Error: {}", e));
                    },
                }
            }
        }

        if let Some(ref m) = msg {
            self.set_status(m);
        }

        // Check if thread finished but we missed the message
        if self.scanning {
            if let Some(ref handle) = self.scan_handle {
                if handle.is_finished() {
                    if let Some(rx) = &self.scan_rx {
                        if let Ok(progress) = rx.recv_timeout(Duration::from_millis(10)) {
                            match progress {
                                ScanProgress::Complete { entries, elapsed } => {
                                    self.shared_progress = None;
                                    let count = entries.len();
                                    self.pool = entries;
                                    self.pool_page = 0;
                                    self.pool_selected = None;
                                    self.set_status(format!("{} results found in {:.2}s", count, elapsed.as_secs_f64()));
                                },
                                ScanProgress::ProgressShared(shared) => {
                                    self.shared_progress = Some(shared);
                                },
                                ScanProgress::Error(e) => {
                                    self.shared_progress = None;
                                    self.set_status(format!("Error: {}", e));
                                },
                                _ => {}
                            }
                        }
                    }
                    self.scanning = false;
                    self.scan_handle = None;
                }
            }
        }
    }

    pub fn update_work_values(&mut self) {
        let pid = match self.pid {
            Some(p) => p,
            None => return,
        };
        if self.work_table.is_empty() {
            return;
        }

        let file = match std::fs::File::open(format!("/proc/{}/mem", pid)) {
            Ok(f) => f,
            Err(_) => return,
        };

        let mut any_fail = false;
        for entry in &mut self.work_table {
            let read_addr = if entry.pointer_chain_offsets.is_empty() {
                entry.address
            } else {
                mem::resolve_chain(pid, entry.address, &entry.pointer_chain_offsets).unwrap_or(entry.address)
            };
            entry.prev_bytes = entry.current_bytes.clone();
            let size = entry.current_bytes.len();
            if let Ok(n) = file.read_at(&mut entry.current_bytes, read_addr as u64) {
                if n < size { entry.current_bytes.truncate(n); }
            } else {
                any_fail = true;
            }
        }
        if any_fail {
            self.read_fail_count += 1;
            if self.read_fail_count > 10 {
                self.process_dead = true;
                self.pid = None;
                self.set_status("⚠ PROCESS DIED — press q to re-select");
            }
        } else {
            self.read_fail_count = 0;
        }
    }

    pub fn refresh_pool_values(&mut self) {
        let pid = match self.pid { Some(p) => p, None => return };
        if self.pool.is_empty() || self.scanning { return; }

        let now = Instant::now();
        if now.duration_since(self.last_pool_refresh) < Duration::from_secs(2) { return; }
        self.last_pool_refresh = now;

        let file = match std::fs::File::open(format!("/proc/{}/mem", pid)) {
            Ok(f) => f,
            Err(_) => return,
        };

        for entry in &mut self.pool {
            let size = entry.bytes.len();
            let mut buf = vec![0u8; size];
            if let Ok(n) = file.read_at(&mut buf, entry.address as u64) {
                if n == size && buf != entry.bytes {
                    entry.display_value = mem::format_value(&buf, entry.value_type);
                }
            }
        }
    }

    pub fn freeze_work_values(&mut self) {
        let pid = match self.pid {
            Some(p) => p,
            None => return,
        };
        if self.work_table.is_empty() {
            return;
        }

        // Try to open with write permission
        let file = match std::fs::File::options()
            .read(true).write(true)
            .open(format!("/proc/{}/mem", pid))
        {
            Ok(f) => f,
            Err(_) => return,
        };

        self.freeze_tick = !self.freeze_tick;
        for entry in &self.work_table {
            if entry.frozen && !entry.freeze_value.is_empty() {
                let write_addr = if entry.pointer_chain_offsets.is_empty() {
                    entry.address
                } else {
                    mem::resolve_chain(pid, entry.address, &entry.pointer_chain_offsets).unwrap_or(entry.address)
                };
                let _ = file.write_all_at(&entry.freeze_value, write_addr as u64);
            }
        }
    }

    pub fn toggle_edit_field(&mut self) {
        if let Some(ref mut modal) = self.edit_modal {
            modal.selected_field = (modal.selected_field + 1) % 8;
        }
    }

    pub fn prev_edit_field(&mut self) {
        if let Some(ref mut modal) = self.edit_modal {
            modal.selected_field = (modal.selected_field + 7) % 8;
        }
    }

    pub fn cycle_value_type(&mut self) {
        if let Some(ref mut modal) = self.edit_modal {
            let all_types = [ValueType::I8, ValueType::I16, ValueType::I32, ValueType::I64,
                ValueType::U8, ValueType::U16, ValueType::U32, ValueType::U64,
                ValueType::F32, ValueType::F64, ValueType::ByteArray];
            if let Some(pos) = all_types.iter().position(|t| *t == modal.value_type) {
                modal.value_type = all_types[(pos + 1) % all_types.len()];
            } else {
                modal.value_type = ValueType::I32;
            }
        }
    }

    pub fn save_edit(&mut self) {
        if let Some(ref modal) = self.edit_modal.clone() {
            let idx = modal.editing_index;
            if idx < self.work_table.len() {
                let addr = usize::from_str_radix(
                    modal.address.trim_start_matches("0x").trim(), 16
                ).unwrap_or(self.work_table[idx].address);

                let vt = modal.value_type;

                let parsed_val = |s: &str| -> Vec<u8> {
                    let trimmed = s.trim();
                    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
                        let v = usize::from_str_radix(hex, 16).unwrap_or(0);
                        mem::numeric_to_bytes(v as f64, vt)
                    } else {
                        mem::numeric_to_bytes(trimmed.parse::<f64>().unwrap_or(0.0), vt)
                    }
                };

                let freeze_value = if vt.size() > 0 && !modal.value.is_empty() {
                    parsed_val(&modal.value)
                } else {
                    self.work_table[idx].freeze_value.clone()
                };

                let current_bytes = parsed_val(&modal.value);
                let after = WorkEntry {
                    name: modal.name.clone(),
                    description: modal.description.clone(),
                    address: addr,
                    value_type: vt,
                    frozen: modal.freeze,
                    freeze_value,
                    current_bytes: current_bytes.clone(),
                    prev_bytes: current_bytes,
                    group: modal.group.clone(),
                    row_color: modal.row_color,
                    pointer_chain_offsets: vec![],
                };
                let before = self.work_table[idx].clone();
                self.push_undo(UndoAction::Edit { idx, before, after: after.clone() });
                self.work_table[idx] = after;

                // Write the new value to process memory if address or value changed
                if let Some(pid) = self.pid {
                    if let Ok(file) = std::fs::File::options()
                        .read(true).write(true)
                        .open(format!("/proc/{}/mem", pid))
                    {
                        let trimmed = modal.value.trim();
                        let bytes = if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
                            let v = usize::from_str_radix(hex, 16).unwrap_or(0);
                            mem::numeric_to_bytes(v as f64, vt)
                        } else {
                            mem::numeric_to_bytes(trimmed.parse::<f64>().unwrap_or(0.0), vt)
                        };
                        let _ = file.write_all_at(&bytes, addr as u64);
                    }
                }

                self.set_status("Entry updated");
            }
            self.edit_modal = None;
        }
    }

    pub fn save_work(&mut self) {
        let save = SaveData {
            pid: self.pid.unwrap_or(0),
            process_name: self.process_name.clone().unwrap_or_default(),
            entries: self.work_table.iter().map(|e| SaveEntry {
                name: e.name.clone(),
                description: e.description.clone(),
                address: format!("0x{:X}", e.address),
                value_type: e.value_type.to_string(),
                frozen: e.frozen,
                freeze_value: e.freeze_value.clone(),
            }).collect(),
        };
        match serde_json::to_string_pretty(&save) {
            Ok(json) => match std::fs::write("memscan_work.json", &json) {
                Ok(_) => self.set_status(format!("Saved {} entries", save.entries.len())),
                Err(e) => self.set_status(format!("Save error: {}", e)),
            },
            Err(e) => self.set_status(format!("Save error: {}", e)),
        }
    }

    pub fn load_work(&mut self) {
        let json = match std::fs::read_to_string("memscan_work.json") {
            Ok(s) => s,
            Err(_) => { self.set_status("No save file (memscan_work.json)"); return; }
        };
        let save: SaveData = match serde_json::from_str(&json) {
            Ok(d) => d,
            Err(e) => { self.set_status(format!("Parse error: {}", e)); return; }
        };
        let before = self.work_table.clone();
        self.work_table = save.entries.into_iter().map(|se| {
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
        self.push_undo(UndoAction::Import { before });
        self.work_selected = if self.work_table.is_empty() { None } else { Some(0) };
        self.set_status(format!("Loaded {} entries", self.work_table.len()));
    }

    pub fn handle_key(&mut self, key: crossterm::event::KeyEvent) {
        match self.mode {
            AppMode::ProcessSelect => self.handle_process_select_key(key),
            AppMode::Main => self.handle_main_key(key),
        }
    }

    fn handle_process_select_key(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => {
                self.should_quit = true;
            },
            KeyCode::Char('r') if self.last_pid.is_some() => {
                if let Some(lpid) = self.last_pid {
                    let lname = self.last_pname.clone().unwrap_or_default();
                    self.pid = Some(lpid);
                    self.process_name = Some(lname.clone());
                self.process_dead = false;
                self.read_fail_count = 0;
                self.mode = AppMode::Main;
                self.set_status(format!("Re-attached to {} (PID {})", lname, lpid));
                }
            },
            KeyCode::Char(c) => {
                self.process_filter.push(c);
                self.selected_process = None;
            },
            KeyCode::Backspace => {
                self.process_filter.pop();
                self.selected_process = None;
            },
            KeyCode::Up => {
                let filtered = self.processes_filtered();
                let len = filtered.len();
                if len > 0 {
                    let current = self.selected_process.unwrap_or(0);
                    self.selected_process = Some(if current == 0 { len - 1 } else { current - 1 });
                }
            },
            KeyCode::Down => {
                let filtered = self.processes_filtered();
                let len = filtered.len();
                if len > 0 {
                    let current = self.selected_process.unwrap_or(0);
                    self.selected_process = Some((current + 1) % len);
                }
            },
            KeyCode::Enter => {
                let idx = self.selected_process.unwrap_or(0);
                let filtered = self.processes_filtered();
                if idx < filtered.len() {
                    let proc = &filtered[idx];
                    self.last_pid = Some(proc.pid);
                    self.last_pname = Some(proc.name.clone());
                    self.pid = Some(proc.pid);
                    self.process_name = Some(proc.name.clone());
                    self.process_dead = false;
                    self.read_fail_count = 0;
                    self.mode = AppMode::Main;
                    let mem_path = format!("/proc/{}/mem", proc.pid);
                    match std::fs::File::open(&mem_path) {
                        Ok(_) => self.set_status(format!("Selected {} (PID {})", proc.name, proc.pid)),
                        Err(e) => self.set_status(format!("Cannot access {}: {}. Try sudo or check ptrace_scope", mem_path, e)),
                    }
                }
            },
            _ => {}
        }
    }

    fn handle_main_key(&mut self, key: crossterm::event::KeyEvent) {
        if self.hex_viewer.is_some() {
            match key.code {
                KeyCode::Esc | KeyCode::Char('v') => self.hex_viewer = None,
                KeyCode::Up => { if let Some(ref mut h) = self.hex_viewer { h.scroll_offset = h.scroll_offset.saturating_sub(16); } },
                KeyCode::Down => { if let Some(ref mut h) = self.hex_viewer { h.scroll_offset = h.scroll_offset.saturating_add(16); } },
                _ => {},
            }
            return;
        }

        if self.patcher.is_some() {
            match key.code {
                KeyCode::Esc => self.patcher = None,
                KeyCode::Enter => {
                    let s = self.patcher.clone().unwrap();
                    let patch: Vec<u8> = s.buffer.split_whitespace()
                        .filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
                    if !patch.is_empty() {
                        self.patcher.as_mut().unwrap().patch = patch.clone();
                        // Write patch to process memory
                        if let Ok(file) = std::fs::File::options()
                            .read(true).write(true)
                            .open(format!("/proc/{}/mem", s.pid))
                        {
                            use std::os::unix::fs::FileExt;
                            let _ = file.write_all_at(&patch, s.address as u64);
                        }
                        self.patcher.as_mut().unwrap().active = true;
                        self.set_status(format!("Patch applied at 0x{:X}", s.address));
                    }
                },
                KeyCode::Char(c) => {
                    if let Some(ref mut p) = self.patcher { p.buffer.push(c); }
                },
                KeyCode::Backspace => {
                    if let Some(ref mut p) = self.patcher { p.buffer.pop(); }
                },
                _ => {},
            }
            return;
        }

        if self.edit_modal.is_some() {
            self.handle_edit_key(key);
            return;
        }

        if self.scan_wizard.step != ScanWizardStep::Inactive {
            self.handle_wizard_key(key);
            return;
        }

        match key.code {
            KeyCode::Esc if self.scanning => {
                self.cancel_scan();
                self.set_status("Scan cancelled");
            },
            KeyCode::Char('q') => {
                // Return to process select
                self.mode = AppMode::ProcessSelect;
                self.pid = None;
                self.process_name = None;
                self.pool.clear();
                self.work_table.clear();
                self.scan_round = 0;
                self.set_status("Select a process");
            },
            KeyCode::Char('s') => {
                self.scan_wizard = ScanWizardState::new();
                self.scan_wizard.step = ScanWizardStep::FirstValueType;
                self.scan_wizard.is_first_scan = true;
            },
            KeyCode::Char('n') => {
                if self.pool.is_empty() {
                    self.set_status("No results to refine. Start a scan first.");
                    return;
                }
                self.scan_wizard = ScanWizardState::new();
                self.scan_wizard.step = ScanWizardStep::NextRefineType;
                self.scan_wizard.is_first_scan = false;
            },
            KeyCode::Char('c') => {
                // Clear pool
                self.pool.clear();
                self.pool_page = 0;
                self.pool_selected = None;
                self.scan_round = 0;
                self.set_status("Pool cleared");
            },
            KeyCode::Tab => {
                // Toggle focus
                self.focus = match self.focus {
                    FocusArea::Pool => FocusArea::WorkTable,
                    FocusArea::WorkTable => FocusArea::Pool,
                };
            },
            KeyCode::Up => {
                match self.focus {
                    FocusArea::Pool => self.pool_prev(),
                    FocusArea::WorkTable => self.work_prev(),
                }
            },
            KeyCode::Down => {
                match self.focus {
                    FocusArea::Pool => self.pool_next(),
                    FocusArea::WorkTable => self.work_next(),
                }
            },
            KeyCode::PageUp
                if self.focus == FocusArea::Pool
                    && self.pool_page > 0 => {
                        self.pool_page -= 1;
                        self.pool_selected = None;
                    },
            KeyCode::PageDown
                if self.focus == FocusArea::Pool => {
                    let max_page = self.pool_page_count().saturating_sub(1);
                    if self.pool_page < max_page {
                        self.pool_page += 1;
                        self.pool_selected = None;
                    }
                },
            KeyCode::Home
                if self.focus == FocusArea::Pool => {
                    self.pool_page = 0;
                    self.pool_selected = None;
                },
            KeyCode::End
                if self.focus == FocusArea::Pool => {
                    self.pool_page = self.pool_page_count().saturating_sub(1);
                    self.pool_selected = None;
                },
            KeyCode::Enter
                if self.focus == FocusArea::Pool => {
                    self.copy_pool_to_work();
                },
            KeyCode::Char('e')
                if self.focus == FocusArea::WorkTable => {
                    self.open_edit_modal();
                },
            KeyCode::Char('d')
                if self.focus == FocusArea::WorkTable => {
                    self.delete_work_entry();
                },
            KeyCode::Char('f')
                if self.focus == FocusArea::WorkTable => {
                    self.toggle_freeze_work_entry();
                },
            KeyCode::Char('a')
                if self.focus == FocusArea::WorkTable => {
                    self.add_blank_work_entry();
                },
            KeyCode::Char('p') => {
                let target = match self.focus {
                    FocusArea::Pool => {
                        let entries = self.pool_page_entries();
                        self.pool_selected.and_then(|i| entries.get(i).map(|e| e.address))
                    },
                    FocusArea::WorkTable => {
                        self.work_selected.and_then(|i| self.work_table.get(i).map(|e| e.address))
                    },
                };
                if let Some(addr) = target {
                    self.scan_wizard = ScanWizardState::new();
                    self.scan_wizard.step = ScanWizardStep::FirstInput;
                    self.scan_wizard.scan_type = ScanType::PointerScan;
                    self.scan_wizard.value_type = ValueType::U64;
                    self.scan_wizard.val1 = format!("0x{:X}", addr);
                    self.scan_wizard.buffer = "0x1000".to_string();
                    self.scan_wizard.cursor = self.scan_wizard.buffer.len();
                    self.scan_wizard.is_first_scan = true;
                    self.set_status(format!("Pointer scan for target 0x{:X}, range 0x1000", addr));
                } else {
                    self.set_status("No entry selected");
                }
            },
            KeyCode::Char('v') => {
                let target = match self.focus {
                    FocusArea::Pool => {
                        let entries = self.pool_page_entries();
                        self.pool_selected.and_then(|i| entries.get(i).map(|e| e.address))
                    },
                    FocusArea::WorkTable => {
                        self.work_selected.and_then(|i| self.work_table.get(i).map(|e| e.address))
                    },
                };
                if let Some(addr) = target {
                    if let Some(pid) = self.pid {
                        self.hex_viewer = Some(HexViewerState { address: addr, pid, scroll_offset: 0 });
                    }
                }
            },
            KeyCode::Char('r') => {
                if let Some(ref scan_kind) = self.last_scan_kind.clone() {
                    match self.pid {
                        Some(pid) => self.begin_scan(scan_kind.clone(), pid, self.last_is_first, self.last_region_filter),
                        None => self.set_status("No process"),
                    }
                } else {
                    self.set_status("No previous scan to re-run");
                }
            },
            // Pool filter input mode
            KeyCode::Char(c) if self.pool_filter_active && self.focus == FocusArea::Pool => {
                self.pool_filter.push(c);
                self.pool_page = 0;
            },
            KeyCode::Backspace if self.pool_filter_active && self.focus == FocusArea::Pool => {
                self.pool_filter.pop();
                self.pool_page = 0;
            },
            KeyCode::Enter | KeyCode::Esc if self.pool_filter_active => {
                self.pool_filter_active = false;
            },
            KeyCode::Char('/') if self.focus == FocusArea::Pool => {
                self.pool_filter_active = true;
            },
            KeyCode::F(1) => {
                self.show_help = !self.show_help;
            },
            KeyCode::Char('+') | KeyCode::Char('=') => {
                self.split_ratio = std::cmp::min(80, self.split_ratio + 5);
                self.set_status(format!("Split: {}/{}", self.split_ratio, 100 - self.split_ratio));
            },
            KeyCode::Char('-') => {
                self.split_ratio = std::cmp::max(30, self.split_ratio - 5);
                self.set_status(format!("Split: {}/{}", self.split_ratio, 100 - self.split_ratio));
            },
            _ => {}
        }
    }

    fn handle_wizard_key(&mut self, key: crossterm::event::KeyEvent) {
        let step = self.scan_wizard.step;
        match step {
            ScanWizardStep::FirstValueType
                | ScanWizardStep::FirstScanType
                | ScanWizardStep::NextRefineType => {
                self.handle_wizard_list(key);
            },
            _ => {
                self.handle_wizard_input(key);
            },
        }
    }

    fn handle_wizard_list(&mut self, key: crossterm::event::KeyEvent) {
        let list_len = match self.scan_wizard.step {
            ScanWizardStep::FirstValueType => 10,
            ScanWizardStep::FirstRegionFilter => RegionFilter::all().len(),
            ScanWizardStep::FirstScanType => first_scan_types().len(),
            ScanWizardStep::NextRefineType => next_scan_types().len(),
            _ => 0,
        };

        match key.code {
            KeyCode::Up
                if list_len > 0 => {
                    self.scan_wizard.selected = if self.scan_wizard.selected == 0 {
                        list_len - 1
                    } else {
                        self.scan_wizard.selected - 1
                    };
                },
            KeyCode::Down
                if list_len > 0 => {
                    self.scan_wizard.selected = (self.scan_wizard.selected + 1) % list_len;
                },
            KeyCode::Enter => self.wizard_advance(),
            KeyCode::Esc => self.wizard_back(),
            _ => {},
        }
    }

    fn handle_wizard_input(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            KeyCode::Esc => self.wizard_back(),
            KeyCode::Enter => self.wizard_advance(),
            KeyCode::Char(c) => {
                self.scan_wizard.buffer.insert(self.scan_wizard.cursor, c);
                self.scan_wizard.cursor += 1;
            },
            KeyCode::Backspace if self.scan_wizard.cursor > 0 => {
                self.scan_wizard.cursor -= 1;
                self.scan_wizard.buffer.remove(self.scan_wizard.cursor);
            },
            KeyCode::Delete if self.scan_wizard.cursor < self.scan_wizard.buffer.len() => {
                self.scan_wizard.buffer.remove(self.scan_wizard.cursor);
            },
            KeyCode::Left if self.scan_wizard.cursor > 0 => {
                self.scan_wizard.cursor -= 1;
            },
            KeyCode::Right if self.scan_wizard.cursor < self.scan_wizard.buffer.len() => {
                self.scan_wizard.cursor += 1;
            },
            KeyCode::Home => self.scan_wizard.cursor = 0,
            KeyCode::End => self.scan_wizard.cursor = self.scan_wizard.buffer.len(),
            _ => {},
        }
    }

    fn wizard_back(&mut self) {
        self.scan_wizard.step = match self.scan_wizard.step {
            ScanWizardStep::FirstValueType | ScanWizardStep::NextRefineType => {
                ScanWizardStep::Inactive
            },
            ScanWizardStep::FirstRegionFilter => ScanWizardStep::FirstValueType,
            ScanWizardStep::FirstScanType => ScanWizardStep::FirstRegionFilter,
            ScanWizardStep::FirstInput => ScanWizardStep::FirstScanType,
            ScanWizardStep::FirstInputSecond => {
                self.scan_wizard.buffer.clear();
                self.scan_wizard.cursor = 0;
                ScanWizardStep::FirstInput
            },
            ScanWizardStep::NextInput => ScanWizardStep::NextRefineType,
            ScanWizardStep::NextInputSecond => {
                self.scan_wizard.buffer.clear();
                self.scan_wizard.cursor = 0;
                ScanWizardStep::NextInput
            },
            ScanWizardStep::Inactive => ScanWizardStep::Inactive,
        };
        if self.scan_wizard.step == ScanWizardStep::Inactive {
            self.scan_wizard.buffer.clear();
            self.scan_wizard.cursor = 0;
            self.scan_wizard.selected = 0;
        }
    }

    fn wizard_advance(&mut self) {
        match self.scan_wizard.step {
            ScanWizardStep::FirstValueType => {
                let types = [
                    ValueType::I8, ValueType::I16, ValueType::I32, ValueType::I64,
                    ValueType::U8, ValueType::U16, ValueType::U32, ValueType::U64,
                    ValueType::F32, ValueType::F64,
                ];
                if self.scan_wizard.selected < types.len() {
                    self.scan_wizard.value_type = types[self.scan_wizard.selected];
                    self.scan_wizard.selected = 0;
                    self.scan_wizard.step = ScanWizardStep::FirstRegionFilter;
                }
            },
            ScanWizardStep::FirstRegionFilter => {
                let filters = RegionFilter::all();
                if self.scan_wizard.selected < filters.len() {
                    self.scan_wizard.region_filter = filters[self.scan_wizard.selected];
                    self.scan_wizard.selected = 0;
                    self.scan_wizard.step = ScanWizardStep::FirstScanType;
                }
            },
            ScanWizardStep::FirstScanType => {
                let types = first_scan_types();
                if self.scan_wizard.selected < types.len() {
                    self.scan_wizard.scan_type = types[self.scan_wizard.selected];
                    self.scan_wizard.selected = 0;
                    self.scan_wizard.buffer.clear();
                    self.scan_wizard.cursor = 0;
                    if self.scan_wizard.scan_type == ScanType::Unknown
                        || !self.scan_wizard.scan_type.needs_value()
                    {
                        self.begin_scan_from_wizard();
                    } else {
                        self.scan_wizard.step = ScanWizardStep::FirstInput;
                    }
                }
            },
            ScanWizardStep::FirstInput => {
                self.scan_wizard.val1 = self.scan_wizard.buffer.clone();
                self.scan_wizard.buffer.clear();
                self.scan_wizard.cursor = 0;
                if self.scan_wizard.scan_type.needs_two_values() {
                    self.scan_wizard.step = ScanWizardStep::FirstInputSecond;
                } else {
                    self.begin_scan_from_wizard();
                }
            },
            ScanWizardStep::FirstInputSecond => {
                self.begin_scan_from_wizard();
            },
            ScanWizardStep::NextRefineType => {
                let types = next_scan_types();
                if self.scan_wizard.selected < types.len() {
                    self.scan_wizard.scan_type = types[self.scan_wizard.selected];
                    self.scan_wizard.selected = 0;
                    self.scan_wizard.buffer.clear();
                    self.scan_wizard.cursor = 0;
                    if !self.scan_wizard.scan_type.needs_value() {
                        self.begin_scan_from_wizard();
                    } else {
                        self.scan_wizard.step = ScanWizardStep::NextInput;
                    }
                }
            },
            ScanWizardStep::NextInput => {
                self.scan_wizard.val1 = self.scan_wizard.buffer.clone();
                self.scan_wizard.buffer.clear();
                self.scan_wizard.cursor = 0;
                if self.scan_wizard.scan_type.needs_two_values() {
                    self.scan_wizard.step = ScanWizardStep::NextInputSecond;
                } else {
                    self.begin_scan_from_wizard();
                }
            },
            ScanWizardStep::NextInputSecond => {
                self.begin_scan_from_wizard();
            },
            ScanWizardStep::Inactive => {},
        }
    }

    fn begin_scan_from_wizard(&mut self) {
        let pid = match self.pid {
            Some(p) => p,
            None => {
                self.set_status("No process selected");
                self.scan_wizard.step = ScanWizardStep::Inactive;
                return;
            }
        };

        let vt = self.scan_wizard.value_type;
        let st = self.scan_wizard.scan_type;
        let val1 = self.scan_wizard.val1.parse::<f64>().unwrap_or(0.0);
        let val2 = self.scan_wizard.buffer.parse::<f64>().unwrap_or(0.0);

        let filter = match st {
            ScanType::Exact => {
                let raw_bytes = mem::numeric_to_bytes(val1, vt);
                ScanKind::Exact { value_type: vt, value: val1, raw_bytes }
            },
            ScanType::Unknown => ScanKind::Unknown { value_type: vt },
            ScanType::Between => ScanKind::Between { value_type: vt, min: val1, max: val2 },
            ScanType::GreaterThan => ScanKind::Compare { op: CompareOp::Gt, value_type: vt, value: val1 },
            ScanType::LessThan => ScanKind::Compare { op: CompareOp::Lt, value_type: vt, value: val1 },
            ScanType::GreaterOrEqual => ScanKind::Compare { op: CompareOp::Ge, value_type: vt, value: val1 },
            ScanType::LessOrEqual => ScanKind::Compare { op: CompareOp::Le, value_type: vt, value: val1 },
            ScanType::Increased => ScanKind::Change { change: ChangeType::Increased },
            ScanType::Decreased => ScanKind::Change { change: ChangeType::Decreased },
            ScanType::Changed => ScanKind::Change { change: ChangeType::Changed },
            ScanType::Unchanged => ScanKind::Change { change: ChangeType::Unchanged },
            ScanType::IncreasedBy => ScanKind::ChangeBy { change: ChangeByType::IncreasedBy, value_type: vt, amount: val1 },
            ScanType::DecreasedBy => ScanKind::ChangeBy { change: ChangeByType::DecreasedBy, value_type: vt, amount: val1 },
            ScanType::ArrayScan => {
                let bytes: Vec<u8> = self.scan_wizard.val1.split_whitespace()
                    .filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
                ScanKind::Exact { value_type: ValueType::ByteArray, value: 0.0, raw_bytes: bytes }
            },
            ScanType::StringScan => {
                let bytes = self.scan_wizard.val1.as_bytes().to_vec();
                ScanKind::Exact { value_type: ValueType::String, value: 0.0, raw_bytes: bytes }
            },
            ScanType::AutoDetect => {
                let val = self.scan_wizard.val1.parse::<f64>().unwrap_or(0.0);
                ScanKind::AutoDetect { value: val }
            },
            ScanType::PointerScan => {
                let target = usize::from_str_radix(
                    self.scan_wizard.val1.trim_start_matches("0x"), 16
                ).unwrap_or(0);
                let range = self.scan_wizard.buffer.parse::<usize>().unwrap_or(0x1000);
                ScanKind::PointerScan { target, range }
            },
        };

        let is_first = self.scan_wizard.is_first_scan;
        let rf = self.scan_wizard.region_filter;
        self.scan_wizard.step = ScanWizardStep::Inactive;
        self.begin_scan(filter, pid, is_first, rf);
    }

    fn begin_scan(&mut self, filter: ScanKind, pid: i32, is_first_scan: bool, region_filter: RegionFilter) {
        self.cancel_scan();
        self.last_scan_kind = Some(filter.clone());
        self.last_is_first = is_first_scan;
        if !is_first_scan {
            self.scan_round += 1;
        }
        self.scanning = true;
        self.scan_progress_pct = 0;
        self.scan_start_time = Instant::now();
        self.set_status("Scanning...");

        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        if matches!(filter, ScanKind::AutoDetect { .. }) {
            // Run 4 scans sequentially in a background thread, merge results
            let placeholder = Arc::new(SharedScanProgress::new(0));
            let val = match &filter { ScanKind::AutoDetect { value } => *value, _ => 0.0 };
            let handle = std::thread::spawn(move || {
                let pid = pid;
                let vt_list = [ValueType::I32, ValueType::I64, ValueType::F32, ValueType::F64];
                let mut all = Vec::new();
                for &vt in &vt_list {
                    let raw = mem::numeric_to_bytes(val, vt);
                    let (stx, srx) = mpsc::channel();
                    mem::scan_first_parallel(pid, ScanKind::Exact { value_type: vt, value: val, raw_bytes: raw }, region_filter, stx, placeholder.clone());
                    while let Ok(prog) = srx.recv_timeout(std::time::Duration::from_secs(60)) {
                        match prog {
                            ScanProgress::Complete { entries, .. } => {
                                for mut e in entries {
                                    e.display_value = format!("{} ({})", mem::format_value(&e.bytes, vt), vt);
                                    all.push(e);
                                }
                                break;
                            },
                            ScanProgress::Error(e) => {
                                let _ = tx.send(ScanProgress::Error(e));
                                return;
                            },
                            _ => {},
                        }
                    }
                }
                all.sort_by_key(|e| e.address);
                all.dedup_by_key(|e| e.address);
                let _ = tx.send(ScanProgress::Complete { entries: all, elapsed: std::time::Instant::now() - std::time::Instant::now() });
            });
            self.scan_handle = Some(handle);
        } else if matches!(filter, ScanKind::PointerScan { .. }) {
            let placeholder = Arc::new(SharedScanProgress::new(0));
            let handle = std::thread::spawn(move || {
                mem::scan_pointer_parallel(pid, filter, tx, placeholder);
            });
            self.scan_handle = Some(handle);
        } else if is_first_scan {
            let placeholder = Arc::new(SharedScanProgress::new(0));
            let handle = std::thread::spawn(move || {
                mem::scan_first_parallel(pid, filter, region_filter, tx, placeholder);
            });
            self.scan_handle = Some(handle);
        } else {
            let entries = self.pool.clone();
            let handle = std::thread::spawn(move || {
                mem::scan_next(pid, entries, filter, tx);
            });
            self.scan_handle = Some(handle);
        }
    }

    fn handle_edit_key(&mut self, key: crossterm::event::KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.edit_modal = None;
            },
            KeyCode::Enter => {
                self.save_edit();
            },
            KeyCode::Tab => {
                self.toggle_edit_field();
            },
            KeyCode::BackTab => {
                self.prev_edit_field();
            },
            KeyCode::Char(c) => {
                if let Some(ref mut modal) = self.edit_modal {
                    match modal.selected_field {
                        0 => { modal.name.push(c); },
                        1 => { modal.description.push(c); },
                        2 => { modal.address.push(c); },
                        3 => {}, // type is cycled, not typed
                    4 => { modal.value.push(c); },
                    5 => { modal.freeze = !modal.freeze; modal.hex_mode = false; },
                        6 => { modal.group.push(c); },
                        7 => { modal.row_color = modal.row_color.cycle(); },
                        _ => {}
                    }
                }
            },
            KeyCode::Backspace => {
                if let Some(ref mut modal) = self.edit_modal {
                    match modal.selected_field {
                        0 => { modal.name.pop(); },
                        1 => { modal.description.pop(); },
                        2 => { modal.address.pop(); },
                        4 => { modal.value.pop(); },
                        6 => { modal.group.pop(); },
                        _ => {}
                    }
                }
            },
            KeyCode::Up => {
                self.prev_edit_field();
            },
            KeyCode::Down => {
                self.toggle_edit_field();
            },
            KeyCode::Left => {
                if let Some(ref mut modal) = self.edit_modal {
                    if matches!(modal.selected_field, 3) {
                        self.cycle_value_type();
                    }
                }
            },
            KeyCode::Right => {
                if let Some(ref mut modal) = self.edit_modal {
                    if matches!(modal.selected_field, 3) {
                        self.cycle_value_type();
                    }
                }
            },
            _ => {}
        }
    }

    fn pool_prev(&mut self) {
        let entries = self.pool_page_entries();
        let len = entries.len();
        if len == 0 { return; }
        let current = self.pool_selected.unwrap_or(0);
        self.pool_selected = Some(if current == 0 { len - 1 } else { current - 1 });
    }

    fn pool_next(&mut self) {
        let entries = self.pool_page_entries();
        let len = entries.len();
        if len == 0 { return; }
        let current = self.pool_selected.unwrap_or(0);
        self.pool_selected = Some((current + 1) % len);
    }

    fn work_prev(&mut self) {
        let len = self.work_table.len();
        if len == 0 { return; }
        let current = self.work_selected.unwrap_or(0);
        self.work_selected = Some(if current == 0 { len - 1 } else { current - 1 });
    }

    fn work_next(&mut self) {
        let len = self.work_table.len();
        if len == 0 { return; }
        let current = self.work_selected.unwrap_or(0);
        self.work_selected = Some((current + 1) % len);
    }

    fn copy_pool_to_work(&mut self) {
        if let Some(selected) = self.pool_selected {
            let entries = self.pool_page_entries();
            if selected < entries.len() {
                let entry = &entries[selected];
                let name = format!("entry_{}", self.work_table.len() + 1);
                // Detect pointer scan results and store chain offset
                let offsets = if !entry.context.is_empty() && entry.value_type == ValueType::U64 {
                    // Parse offset from display_value like "→ 0xXXXX (+N)" or "→ 0xXXXX (-N)"
                    let off = entry.display_value.rsplit_once('(')
                        .and_then(|(_, rest)| rest.trim_end_matches(')').parse::<isize>().ok())
                        .map(|v| v.unsigned_abs())
                        .unwrap_or(0);
                    vec![off]
                } else {
                    vec![]
                };
                let idx = self.work_table.len();
                self.work_table.push(WorkEntry {
                    name,
                    description: String::new(),
                    address: entry.address,
                    value_type: entry.value_type,
                    frozen: false,
                    freeze_value: entry.bytes.clone(),
                    current_bytes: entry.bytes.clone(),
                    prev_bytes: entry.bytes.clone(),
                    group: String::new(),
                    row_color: RowColor::Default,
                    pointer_chain_offsets: offsets,
                });
                self.push_undo(UndoAction::Add { idx, entry: self.work_table[idx].clone() });
                self.focus = FocusArea::WorkTable;
                self.work_selected = Some(self.work_table.len() - 1);
                self.set_status("Added to work table");
            }
        }
    }

    fn open_edit_modal(&mut self) {
        if let Some(idx) = self.work_selected {
            if idx < self.work_table.len() {
                let entry = &self.work_table[idx];
                let cur_val_display = mem::format_value(&entry.current_bytes, entry.value_type);
                let auto_hex = entry.value_type == ValueType::U64
                    || entry.value_type == ValueType::ByteArray
                    || !entry.pointer_chain_offsets.is_empty();
                self.edit_modal = Some(EditModalState {
                    editing_index: idx,
                    selected_field: 0,
                    name: entry.name.clone(),
                    description: entry.description.clone(),
                    address: format!("0x{:X}", entry.address),
                    value_type: entry.value_type,
                    value: cur_val_display.clone(),
                    hex_mode: auto_hex,
                    freeze: entry.frozen,
                    group: entry.group.clone(),
                    row_color: entry.row_color,
                });
            }
        }
    }

    fn delete_work_entry(&mut self) {
        if let Some(idx) = self.work_selected {
            if idx < self.work_table.len() {
                let entry = self.work_table[idx].clone();
                self.work_table.remove(idx);
                self.push_undo(UndoAction::Delete { idx, entry });
                if !self.work_table.is_empty() {
                    self.work_selected = Some(std::cmp::min(idx, self.work_table.len() - 1));
                } else {
                    self.work_selected = None;
                }
                self.set_status("Entry deleted");
            }
        }
    }

    fn toggle_freeze_work_entry(&mut self) {
        if let Some(idx) = self.work_selected {
            if idx < self.work_table.len() {
                let was_frozen = self.work_table[idx].frozen;
                self.work_table[idx].frozen = !self.work_table[idx].frozen;
                self.push_undo(UndoAction::FreezeToggle { idx, was_frozen });
                if self.work_table[idx].frozen {
                    // Read current value as freeze value
                    if let Some(pid) = self.pid {
                        if let Ok(file) = std::fs::File::open(format!("/proc/{}/mem", pid)) {
                            let size = std::cmp::max(1, self.work_table[idx].value_type.size());
                            let mut buf = vec![0u8; size];
                            if let Ok(n) = file.read_at(&mut buf, self.work_table[idx].address as u64) {
                                buf.truncate(n);
                                self.work_table[idx].freeze_value = buf;
                            }
                        }
                    }
                    self.set_status("Frozen");
                } else {
                    self.set_status("Unfrozen");
                }
            }
        }
    }

    fn push_undo(&mut self, action: UndoAction) {
        self.undo_stack.push(action);
        if self.undo_stack.len() > 100 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) {
        let action = match self.undo_stack.pop() {
            Some(a) => a,
            None => { self.set_status("Nothing to undo"); return; }
        };
        let desc = match &action {
            UndoAction::Add { idx, entry } => {
                self.work_table.remove(*idx);
                format!("Undo: added {} at 0x{:X}", entry.name, entry.address)
            },
            UndoAction::Delete { idx, entry } => {
                self.work_table.insert(*idx, entry.clone());
                format!("Undo: deleted {}", entry.name)
            },
            UndoAction::Edit { idx, before, after } => {
                self.work_table[*idx] = before.clone();
                format!("Undo: edited {}", after.name)
            },
            UndoAction::FreezeToggle { idx, was_frozen } => {
                self.work_table[*idx].frozen = *was_frozen;
                "Undo: freeze toggle".to_string()
            },
            UndoAction::ClearAll { entries } => {
                self.work_table = entries.clone();
                self.work_selected = None;
                "Undo: clear all".to_string()
            },
            UndoAction::Import { before } => {
                self.work_table = before.clone();
                "Undo: import".to_string()
            },
        };
        self.redo_stack.push(action);
        self.set_status(desc);
    }

    pub fn redo(&mut self) {
        let action = match self.redo_stack.pop() {
            Some(a) => a,
            None => { self.set_status("Nothing to redo"); return; }
        };
        let desc: String = match &action {
            UndoAction::Delete { idx, entry } => {
                self.work_table.insert(*idx, entry.clone());
                format!("Redo: deleted {}", entry.name)
            },
            UndoAction::Add { idx, .. } => {
                self.work_table.remove(*idx);
                "Redo: added entry".to_string()
            },
            UndoAction::Edit { idx, before: _, after } => {
                self.work_table[*idx] = after.clone();
                format!("Redo: edited {}", after.name)
            },
            UndoAction::FreezeToggle { idx, was_frozen } => {
                self.work_table[*idx].frozen = !was_frozen;
                "Redo: freeze toggle".to_string()
            },
            UndoAction::ClearAll { .. } => {
                self.work_table.clear();
                "Redo: clear all".to_string()
            },
            UndoAction::Import { .. } => {
                self.set_status("Redo: import");
                return;
            },
        };
        self.undo_stack.push(action);
        self.set_status(desc);
    }

    fn add_blank_work_entry(&mut self) {
        let idx = self.work_table.len();
        self.work_table.push(WorkEntry {
            name: format!("new_{}", idx + 1),
            description: String::new(),
            address: 0,
            value_type: ValueType::I32,
            frozen: false,
            freeze_value: vec![0u8; 4],
            current_bytes: vec![0u8; 4],
            prev_bytes: vec![0u8; 4],
            group: String::new(),
            row_color: RowColor::Default,
            pointer_chain_offsets: vec![],
        });
        self.push_undo(UndoAction::Add { idx, entry: self.work_table[idx].clone() });
        self.work_selected = Some(idx);
        self.set_status("Blank entry added. Press 'e' to edit.");
    }
}

mod process {
    use crate::process;
    pub use process::*;
}


