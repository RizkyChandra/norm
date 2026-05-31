use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ValueType {
    I8, I16, I32, I64,
    U8, U16, U32, U64,
    F32, F64,
    ByteArray,
    #[allow(dead_code)]
    String,
}

impl ValueType {
    pub fn size(&self) -> usize {
        match self {
            ValueType::I8 | ValueType::U8 => 1,
            ValueType::I16 | ValueType::U16 => 2,
            ValueType::I32 | ValueType::U32 | ValueType::F32 => 4,
            ValueType::I64 | ValueType::U64 | ValueType::F64 => 8,
            ValueType::ByteArray | ValueType::String => 0,
        }
    }

    #[allow(dead_code)]
    pub fn all() -> &'static [ValueType] {
        &[ValueType::I8, ValueType::I16, ValueType::I32, ValueType::I64,
          ValueType::U8, ValueType::U16, ValueType::U32, ValueType::U64,
          ValueType::F32, ValueType::F64, ValueType::ByteArray]
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValueType::I8 => write!(f, "i8"),
            ValueType::I16 => write!(f, "i16"),
            ValueType::I32 => write!(f, "i32"),
            ValueType::I64 => write!(f, "i64"),
            ValueType::U8 => write!(f, "u8"),
            ValueType::U16 => write!(f, "u16"),
            ValueType::U32 => write!(f, "u32"),
            ValueType::U64 => write!(f, "u64"),
            ValueType::F32 => write!(f, "f32"),
            ValueType::F64 => write!(f, "f64"),
            ValueType::ByteArray => write!(f, "bytes"),
            ValueType::String => write!(f, "str"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CompareOp { Gt, Lt, Ge, Le }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChangeType { Increased, Decreased, Changed, Unchanged }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChangeByType { IncreasedBy, DecreasedBy }

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScanType {
    Exact,
    Unknown,
    Between,
    GreaterThan,
    LessThan,
    GreaterOrEqual,
    LessOrEqual,
    Increased,
    Decreased,
    Changed,
    Unchanged,
    IncreasedBy,
    DecreasedBy,
    PointerScan,
    ArrayScan,
    StringScan,
    AutoDetect,
}

impl ScanType {
    pub fn needs_value(&self) -> bool {
        matches!(self, ScanType::Exact | ScanType::Between | ScanType::GreaterThan
            | ScanType::LessThan | ScanType::GreaterOrEqual | ScanType::LessOrEqual
            | ScanType::IncreasedBy | ScanType::DecreasedBy | ScanType::PointerScan
            | ScanType::ArrayScan | ScanType::StringScan
            | ScanType::AutoDetect)
    }

    pub fn needs_two_values(&self) -> bool {
        matches!(self, ScanType::Between | ScanType::PointerScan)
    }

    pub fn display(&self) -> &'static str {
        match self {
            ScanType::Exact => "Exact Value",
            ScanType::Unknown => "Unknown Initial",
            ScanType::Between => "Between",
            ScanType::GreaterThan => "Greater Than (>)",
            ScanType::LessThan => "Less Than (<)",
            ScanType::GreaterOrEqual => "Greater or Equal (>=)",
            ScanType::LessOrEqual => "Less or Equal (<=)",
            ScanType::Increased => "Increased",
            ScanType::Decreased => "Decreased",
            ScanType::Changed => "Changed",
            ScanType::Unchanged => "Unchanged",
            ScanType::IncreasedBy => "Increased By",
            ScanType::DecreasedBy => "Decreased By",
            ScanType::PointerScan => "Pointer Scan",
            ScanType::ArrayScan => "Array Scan (hex)",
            ScanType::StringScan => "String Scan",
            ScanType::AutoDetect => "Auto Detect",
        }
    }
}

pub fn first_scan_types() -> &'static [ScanType] {
    &[ScanType::Exact, ScanType::Unknown, ScanType::Between,
      ScanType::GreaterThan, ScanType::LessThan,
      ScanType::GreaterOrEqual, ScanType::LessOrEqual,
      ScanType::PointerScan,
      ScanType::ArrayScan, ScanType::StringScan,
      ScanType::AutoDetect]
}

pub fn next_scan_types() -> &'static [ScanType] {
    &[ScanType::Increased, ScanType::Decreased, ScanType::Changed,
      ScanType::Unchanged, ScanType::IncreasedBy, ScanType::DecreasedBy,
      ScanType::Exact, ScanType::Between,
      ScanType::GreaterThan, ScanType::LessThan,
      ScanType::GreaterOrEqual, ScanType::LessOrEqual]
}

#[derive(Debug, Clone)]
pub enum ScanKind {
    Exact { value_type: ValueType, value: f64, raw_bytes: Vec<u8> },
    Unknown { value_type: ValueType },
    Between { value_type: ValueType, min: f64, max: f64 },
    Compare { op: CompareOp, value_type: ValueType, value: f64 },
    Change { change: ChangeType },
    ChangeBy { change: ChangeByType, value_type: ValueType, amount: f64 },
    PointerScan { target: usize, range: usize },
    AutoDetect { value: f64 },
}

impl ScanKind {
    pub fn value_type(&self) -> ValueType {
        match self {
            ScanKind::Exact { value_type, .. } => *value_type,
            ScanKind::Unknown { value_type } => *value_type,
            ScanKind::Between { value_type, .. } => *value_type,
            ScanKind::Compare { value_type, .. } => *value_type,
            ScanKind::Change { .. } => ValueType::I32,
            ScanKind::ChangeBy { value_type, .. } => *value_type,
            ScanKind::PointerScan { .. } => ValueType::U64,
            ScanKind::AutoDetect { .. } => ValueType::I32,
        }
    }

}

impl fmt::Display for ScanKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanKind::Exact { value_type, value, .. } => write!(f, "exact {} {}", value_type, value),
            ScanKind::Unknown { value_type } => write!(f, "unknown {}", value_type),
            ScanKind::Between { value_type, min, max } => write!(f, "between {} {} {}", value_type, min, max),
            ScanKind::Compare { op, value_type, value } => {
                let op_str = match op {
                    CompareOp::Gt => "gt",
                    CompareOp::Lt => "lt",
                    CompareOp::Ge => "ge",
                    CompareOp::Le => "le",
                };
                write!(f, "{} {} {}", op_str, value_type, value)
            },
            ScanKind::Change { change } => {
                let s = match change {
                    ChangeType::Increased => "increased",
                    ChangeType::Decreased => "decreased",
                    ChangeType::Changed => "changed",
                    ChangeType::Unchanged => "unchanged",
                };
                write!(f, "{}", s)
            },
            ScanKind::ChangeBy { change, value_type, amount } => {
                let s = match change {
                    ChangeByType::IncreasedBy => "inc_by",
                    ChangeByType::DecreasedBy => "dec_by",
                };
                write!(f, "{} {} {}", s, value_type, amount)
            },
            ScanKind::PointerScan { target, range } => {
                write!(f, "pointer 0x{:X} ± {}", target, range)
            },
            ScanKind::AutoDetect { value } => {
                write!(f, "auto-detect {}", value)
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct MemoryRegion {
    pub start: usize,
    pub end: usize,
    pub perms: String,
    #[allow(dead_code)]
    pub pathname: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolEntry {
    pub address: usize,
    pub bytes: Vec<u8>,
    pub value_type: ValueType,
    pub display_value: String,
    pub context: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum RowColor { Default, Green, Red, Cyan, Yellow }

impl RowColor {
    pub fn cycle(&self) -> Self {
        match self {
            RowColor::Default => RowColor::Green,
            RowColor::Green => RowColor::Red,
            RowColor::Red => RowColor::Cyan,
            RowColor::Cyan => RowColor::Yellow,
            RowColor::Yellow => RowColor::Default,
        }
    }
    pub fn display(&self) -> &'static str {
        match self {
            RowColor::Default => "Default",
            RowColor::Green => "Green",
            RowColor::Red => "Red",
            RowColor::Cyan => "Cyan",
            RowColor::Yellow => "Yellow",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkEntry {
    pub name: String,
    pub description: String,
    pub address: usize,
    pub value_type: ValueType,
    pub frozen: bool,
    pub freeze_value: Vec<u8>,
    pub current_bytes: Vec<u8>,
    pub prev_bytes: Vec<u8>,
    pub group: String,
    pub row_color: RowColor,
    pub pointer_chain_offsets: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: i32,
    pub name: String,
    pub state: String,
}

#[derive(Debug, Clone)]
pub enum ScanProgress {
    Started,
    Progress { pct: u8, found: usize, _total_regions: usize },
    ProgressShared(Arc<SharedScanProgress>),
    Complete { entries: Vec<PoolEntry>, elapsed: std::time::Duration },
    Capped(usize),
    Error(String),
}

pub struct SharedScanProgress {
    pub thread_scanned: Vec<AtomicUsize>,
    pub thread_total: Vec<AtomicUsize>,
    pub thread_matches: Vec<AtomicUsize>,
    pub is_done: AtomicBool,
}

impl std::fmt::Debug for SharedScanProgress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedScanProgress")
            .field("num_threads", &self.thread_scanned.len())
            .field("is_done", &self.is_done.load(Ordering::Relaxed))
            .finish()
    }
}

impl SharedScanProgress {
    pub fn new(num_threads: usize) -> Self {
        let mut thread_scanned = Vec::with_capacity(num_threads);
        let mut thread_total = Vec::with_capacity(num_threads);
        let mut thread_matches = Vec::with_capacity(num_threads);
        for _ in 0..num_threads {
            thread_scanned.push(AtomicUsize::new(0));
            thread_total.push(AtomicUsize::new(0));
            thread_matches.push(AtomicUsize::new(0));
        }
        SharedScanProgress {
            thread_scanned,
            thread_total,
            thread_matches,
            is_done: AtomicBool::new(false),
        }
    }

    pub fn total_scanned(&self) -> usize {
        self.thread_scanned.iter().map(|c| c.load(Ordering::Relaxed)).sum()
    }

    pub fn total_assigned(&self) -> usize {
        self.thread_total.iter().map(|c| c.load(Ordering::Relaxed)).sum()
    }

    pub fn overall_pct(&self) -> u8 {
        let total = self.total_assigned();
        if total == 0 { return 100; }
        let done = self.total_scanned();
        std::cmp::min((done * 100 / total) as u8, 100)
    }

    pub fn total_matches(&self) -> usize {
        self.thread_matches.iter().map(|c| c.load(Ordering::Relaxed)).sum()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AppMode {
    ProcessSelect,
    Main,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FocusArea {
    Pool,
    WorkTable,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RegionFilter { AllWritable, HeapAnon, Stack, HeapStack }

impl RegionFilter {
    pub fn all() -> &'static [RegionFilter] {
        &[RegionFilter::AllWritable, RegionFilter::HeapAnon,
          RegionFilter::Stack, RegionFilter::HeapStack]
    }
    pub fn display(&self) -> &'static str {
        match self {
            RegionFilter::AllWritable => "All Writable",
            RegionFilter::HeapAnon => "Heap + Anonymous",
            RegionFilter::Stack => "Stack Only",
            RegionFilter::HeapStack => "Heap + Stack",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScanWizardStep {
    Inactive,
    FirstValueType,
    FirstRegionFilter,
    FirstScanType,
    FirstInput,
    FirstInputSecond,
    NextRefineType,
    NextInput,
    NextInputSecond,
}

#[derive(Debug, Clone)]
pub struct ScanWizardState {
    pub step: ScanWizardStep,
    pub selected: usize,
    pub value_type: ValueType,
    pub region_filter: RegionFilter,
    pub scan_type: ScanType,
    pub val1: String,
    pub buffer: String,
    pub cursor: usize,
    pub is_first_scan: bool,
}

impl ScanWizardState {
    pub fn new() -> Self {
        ScanWizardState {
            step: ScanWizardStep::Inactive,
            selected: 0,
            value_type: ValueType::I32,
            region_filter: RegionFilter::AllWritable,
            scan_type: ScanType::Exact,
            val1: String::new(),
            buffer: String::new(),
            cursor: 0,
            is_first_scan: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PatchState {
    pub address: usize,
    pub pid: i32,
    #[allow(dead_code)]
    pub original: Vec<u8>,
    pub patch: Vec<u8>,
    pub buffer: String,
    pub active: bool,
}

#[derive(Debug, Clone)]
pub struct HexViewerState {
    pub address: usize,
    pub pid: i32,
    pub scroll_offset: isize, // bytes from center
}

#[derive(Debug, Clone)]
pub struct EditModalState {
    pub editing_index: usize,
    pub selected_field: usize,
    pub name: String,
    pub description: String,
    pub address: String,
    pub value_type: ValueType,
    pub value: String,
    pub hex_mode: bool,
    pub freeze: bool,
    pub group: String,
    pub row_color: RowColor,
}

#[derive(Serialize, Deserialize)]
pub struct SaveEntry {
    pub name: String,
    pub description: String,
    pub address: String,
    pub value_type: String,
    pub frozen: bool,
    pub freeze_value: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
pub struct SaveData {
    pub pid: i32,
    pub process_name: String,
    pub entries: Vec<SaveEntry>,
}

#[derive(Debug, Clone)]
pub enum UndoAction {
    Add { idx: usize, entry: WorkEntry },
    Delete { idx: usize, entry: WorkEntry },
    Edit { idx: usize, before: WorkEntry, after: WorkEntry },
    FreezeToggle { idx: usize, was_frozen: bool },
    #[allow(dead_code)]
    ClearAll { entries: Vec<WorkEntry> },
    Import { before: Vec<WorkEntry> },
}
