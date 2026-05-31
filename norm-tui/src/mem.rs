use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Sender;
use crate::types::*;

fn is_anonymous_region(r: &MemoryRegion) -> bool {
    // Anonymous = no pathname, or kernel-special named regions like [heap], [stack]
    r.pathname.is_empty() || r.pathname.starts_with('[')
}

pub fn parse_maps(content: &str) -> Vec<MemoryRegion> {
    let mut regions = Vec::new();
    for line in content.lines() {
        let parts: Vec<&str> = line.splitn(6, ' ').collect();
        if parts.len() < 5 {
            continue;
        }
        let addr_parts: Vec<&str> = parts[0].split('-').collect();
        if addr_parts.len() != 2 {
            continue;
        }
        let start = usize::from_str_radix(addr_parts[0], 16).unwrap_or(0);
        let end = usize::from_str_radix(addr_parts[1], 16).unwrap_or(0);
        let perms = parts[1].to_string();
        let pathname = if parts.len() > 5 { parts[5].to_string() } else { String::new() };
        regions.push(MemoryRegion { start, end, perms, pathname });
    }
    regions
}

#[allow(dead_code)]
pub fn read_memory(file: &File, addr: usize, size: usize) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; size];
    let n = file.read_at(&mut buf, addr as u64)?;
    buf.truncate(n);
    Ok(buf)
}

#[allow(dead_code)]
pub fn write_memory(file: &File, addr: usize, data: &[u8]) -> io::Result<()> {
    file.write_all_at(data, addr as u64)?;
    Ok(())
}

pub fn bytes_to_f64(bytes: &[u8], vt: ValueType) -> f64 {
    if bytes.is_empty() {
        return 0.0;
    }
    match vt {
        ValueType::I8 => i8::from_ne_bytes([bytes[0]]) as f64,
        ValueType::I16 => i16::from_ne_bytes([bytes[0], bytes[1]]) as f64,
        ValueType::I32 => i32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f64,
        ValueType::I64 => {
            if bytes.len() < 8 { return 0.0; }
            i64::from_ne_bytes(bytes[..8].try_into().unwrap()) as f64
        },
        ValueType::U8 => bytes[0] as f64,
        ValueType::U16 => u16::from_ne_bytes([bytes[0], bytes[1]]) as f64,
        ValueType::U32 => u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f64,
        ValueType::U64 => {
            if bytes.len() < 8 { return 0.0; }
            u64::from_ne_bytes(bytes[..8].try_into().unwrap()) as f64
        },
        ValueType::F32 => f32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f64,
        ValueType::F64 => {
            if bytes.len() < 8 { return 0.0; }
            f64::from_ne_bytes(bytes[..8].try_into().unwrap())
        },
        ValueType::ByteArray | ValueType::String => 0.0,
    }
}

pub fn format_value(bytes: &[u8], vt: ValueType) -> String {
    if bytes.is_empty() {
        return "N/A".to_string();
    }
    match vt {
        ValueType::I8 => i8::from_ne_bytes([bytes[0]]).to_string(),
        ValueType::I16 => i16::from_ne_bytes([bytes[0], bytes[1]]).to_string(),
        ValueType::I32 => i32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).to_string(),
        ValueType::I64 => {
            if bytes.len() < 8 { return "?".to_string(); }
            i64::from_ne_bytes(bytes[..8].try_into().unwrap()).to_string()
        },
        ValueType::U8 => bytes[0].to_string(),
        ValueType::U16 => u16::from_ne_bytes([bytes[0], bytes[1]]).to_string(),
        ValueType::U32 => u32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]).to_string(),
        ValueType::U64 => {
            if bytes.len() < 8 { return "?".to_string(); }
            u64::from_ne_bytes(bytes[..8].try_into().unwrap()).to_string()
        },
        ValueType::F32 => format!("{:.4}", f32::from_ne_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        ValueType::F64 => {
            if bytes.len() < 8 { return "?".to_string(); }
            format!("{:.4}", f64::from_ne_bytes(bytes[..8].try_into().unwrap()))
        },
        ValueType::ByteArray => {
            bytes.iter().map(|b| format!("{:02X}", b)).collect::<Vec<_>>().join(" ")
        },
        ValueType::String => String::from_utf8_lossy(bytes).to_string(),
    }
}

pub fn numeric_to_bytes(val: f64, vt: ValueType) -> Vec<u8> {
    match vt {
        ValueType::I8 => (val as i8).to_ne_bytes().to_vec(),
        ValueType::I16 => (val as i16).to_ne_bytes().to_vec(),
        ValueType::I32 => (val as i32).to_ne_bytes().to_vec(),
        ValueType::I64 => (val as i64).to_ne_bytes().to_vec(),
        ValueType::U8 => (val as u8).to_ne_bytes().to_vec(),
        ValueType::U16 => (val as u16).to_ne_bytes().to_vec(),
        ValueType::U32 => (val as u32).to_ne_bytes().to_vec(),
        ValueType::U64 => (val as u64).to_ne_bytes().to_vec(),
        ValueType::F32 => (val as f32).to_ne_bytes().to_vec(),
        ValueType::F64 => val.to_ne_bytes().to_vec(),
        ValueType::ByteArray | ValueType::String => vec![],
    }
}

pub fn parse_value_type(s: &str) -> Result<ValueType, String> {
    match s.to_lowercase().as_str() {
        "i8" => Ok(ValueType::I8),
        "i16" => Ok(ValueType::I16),
        "i32" | "int" | "int32" => Ok(ValueType::I32),
        "i64" | "int64" | "long" => Ok(ValueType::I64),
        "u8" | "byte" | "uint8" => Ok(ValueType::U8),
        "u16" | "uint16" | "ushort" => Ok(ValueType::U16),
        "u32" | "uint32" | "uint" => Ok(ValueType::U32),
        "u64" | "uint64" | "ulong" => Ok(ValueType::U64),
        "f32" | "float" => Ok(ValueType::F32),
        "f64" | "double" => Ok(ValueType::F64),
        "bytes" | "bytearray" => Ok(ValueType::ByteArray),
        "str" | "string" => Ok(ValueType::String),
        _ => Err(format!("Unknown type: {}", s)),
    }
}

fn compare_bytes(bytes: &[u8], vt: ValueType, filter: &ScanKind, old_bytes: Option<&[u8]>) -> bool {
    match filter {
        ScanKind::Exact { raw_bytes, .. } => bytes == raw_bytes.as_slice(),
        ScanKind::Unknown { .. } => true,
        ScanKind::Between { min, max, .. } => {
            let v = bytes_to_f64(bytes, vt);
            v >= *min && v <= *max
        },
        ScanKind::Compare { op, value, .. } => {
            let v = bytes_to_f64(bytes, vt);
            match op {
                CompareOp::Gt => v > *value,
                CompareOp::Lt => v < *value,
                CompareOp::Ge => v >= *value,
                CompareOp::Le => v <= *value,
            }
        },
        ScanKind::Change { change } => {
            if let Some(old) = old_bytes {
                let old_v = bytes_to_f64(old, vt);
                let cur_v = bytes_to_f64(bytes, vt);
                let epsilon = if matches!(vt, ValueType::F32 | ValueType::F64) { f64::EPSILON * 100.0 } else { 0.0 };
                match change {
                    ChangeType::Increased => cur_v > old_v,
                    ChangeType::Decreased => cur_v < old_v,
                    ChangeType::Changed => (cur_v - old_v).abs() > epsilon,
                    ChangeType::Unchanged => (cur_v - old_v).abs() <= epsilon,
                }
            } else {
                matches!(change, ChangeType::Unchanged)
            }
        },
            ScanKind::PointerScan { .. } | ScanKind::AutoDetect { .. } => {
                // Not used — these have their own comparison logic
                false
            },
            ScanKind::ChangeBy { change, amount, .. } => {
            if let Some(old) = old_bytes {
                let old_v = bytes_to_f64(old, vt);
                let cur_v = bytes_to_f64(bytes, vt);
                let diff = cur_v - old_v;
                let epsilon = if matches!(vt, ValueType::F32 | ValueType::F64) { f64::EPSILON * 100.0 } else { 0.0 };
                match change {
                    ChangeByType::IncreasedBy => (diff - *amount).abs() <= epsilon,
                    ChangeByType::DecreasedBy => (diff + *amount).abs() <= epsilon,
                }
            } else {
                false
            }
        },
    }
}

pub fn scan_first_parallel(pid: i32, filter: ScanKind, region_filter: RegionFilter, tx: Sender<ScanProgress>, _placeholder: Arc<SharedScanProgress>) {
    let _ = tx.send(ScanProgress::Started);
    let start = std::time::Instant::now();

    let maps_content = match std::fs::read_to_string(format!("/proc/{}/maps", pid)) {
        Ok(c) => c,
        Err(e) => {
            let hint = match e.raw_os_error() {
                Some(3) => " (process exited)",
                Some(13) => " (need same UID or root; try `sudo` or set /proc/sys/kernel/yama/ptrace_scope to 0)",
                _ => "",
            };
            let _ = tx.send(ScanProgress::Error(format!("Cannot read /proc/{}/maps: {}{}", pid, e, hint)));
            return;
        }
    };
    let is_unknown = matches!(filter, ScanKind::Unknown { .. });
    let regions = parse_maps(&maps_content);
    let writable: Vec<MemoryRegion> = regions.into_iter()
        .filter(|r| r.perms.contains('r') && r.perms.contains('w'))
        .filter(|r| !is_unknown || is_anonymous_region(r))
        .filter(|r| match region_filter {
            RegionFilter::AllWritable => true,
            RegionFilter::HeapAnon => r.pathname.is_empty() || r.pathname == "[heap]",
            RegionFilter::Stack => r.pathname == "[stack]",
            RegionFilter::HeapStack => r.pathname.is_empty() || r.pathname == "[heap]" || r.pathname == "[stack]",
        })
        .collect();

    if writable.is_empty() {
        let _ = tx.send(ScanProgress::Complete { entries: vec![], elapsed: start.elapsed() });
        return;
    }

    let vt = filter.value_type();
    // For ByteArray/String, val_size = pattern length, otherwise vt.size()
    let pattern_bytes = match &filter {
        ScanKind::Exact { raw_bytes, .. } if matches!(vt, ValueType::ByteArray | ValueType::String) => raw_bytes.len(),
        _ => 0,
    };
    let val_size = if pattern_bytes > 0 { pattern_bytes } else { std::cmp::max(1, vt.size()) };
    let step = if is_unknown { std::cmp::max(1, vt.size()) } else { 1 };
    let total_regions = writable.len();

    // Partition regions into fixed chunks, one per worker thread.
    // Unknown scans are heavy — use fewer threads (4) to reduce target process jitter.
    let raw_cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let max_threads = if is_unknown { 4 } else { 8 };
    let num_threads = std::cmp::min(raw_cores, max_threads);
    let num_threads = std::cmp::min(num_threads, total_regions);

    // Byte-weighted chunk boundaries
    let total_bytes: usize = writable.iter().map(|r| r.end - r.start).sum();
    let target = total_bytes.div_ceil(num_threads);
    let mut chunk_regions: Vec<Vec<usize>> = (0..num_threads).map(|_| vec![]).collect();
    {
        let mut ci = 0usize;
        let mut acc = 0usize;
        for (ri, r) in writable.iter().enumerate() {
            let sz = r.end - r.start;
            chunk_regions[ci].push(ri);
            acc += sz;
            if acc >= target && ci + 1 < num_threads {
                ci += 1;
                acc = 0;
            }
        }
    }
    // Drop empty trailing chunks
    chunk_regions.truncate(chunk_regions.iter().position(|c| c.is_empty()).unwrap_or(num_threads));
    let actual_threads = chunk_regions.len();

    let max_entries = if is_unknown { 200_000 } else { 2_000_000 };
    let per_thread_cap = max_entries / actual_threads + 1;

    let shared = Arc::new(SharedScanProgress::new(actual_threads));
    let _ = tx.send(ScanProgress::ProgressShared(shared.clone()));

    let regions = Arc::new(writable);

    // Pre-compute total bytes per thread and store in shared state
    let thread_totals: Vec<usize> = chunk_regions.iter().map(|indices| {
        indices.iter().map(|&ri| regions[ri].end - regions[ri].start).sum()
    }).collect();
    for (ti, total) in thread_totals.iter().enumerate() {
        shared.thread_total[ti].store(*total, Ordering::Relaxed);
    }

    let mut handles = Vec::with_capacity(actual_threads);
    for (ti, indices) in chunk_regions.into_iter().enumerate() {
        if indices.is_empty() { continue; }

        let filter = filter.clone();
        let shared = shared.clone();
        let regions = regions.clone();

        let handle = std::thread::spawn(move || {
            let file = match File::open(format!("/proc/{}/mem", pid)) {
                Ok(f) => f,
                Err(_) => return (ti, vec![]),
            };

            let mut results: Vec<PoolEntry> = Vec::with_capacity(per_thread_cap.min(1000));
            let chunk_size = 65536usize;
            let mut scanned = 0usize;
            let progress_interval = chunk_size * 4;

            for &ri in &indices {
                if results.len() >= per_thread_cap { break; }

                let region = &regions[ri];
                let mut offset = 0usize;
                let region_size = region.end - region.start;

                while offset < region_size && results.len() < per_thread_cap {
                    let read_size = std::cmp::min(chunk_size, region_size - offset);
                    let mut buf = vec![0u8; read_size];

                    match file.read_at(&mut buf, (region.start + offset) as u64) {
                        Ok(n) if n > 0 && n >= val_size => {
                            let scan_end = n - val_size + 1;
                            let mut pos = 0;
                            while pos < scan_end {
                                let addr = region.start + offset + pos;
                                let value_bytes = &buf[pos..pos + val_size];
                                if compare_bytes(value_bytes, vt, &filter, None) {
                                    // Skip format_value for unknown scans (huge alloc saving)
                                    let display = if is_unknown { ".".to_string() } else { format_value(value_bytes, vt) };
                                    results.push(PoolEntry {
                                        address: addr,
                                        bytes: value_bytes.to_vec(),
                                        value_type: vt,
                                        display_value: display,
                                        context: String::new(),
                                    });
                                }
                                pos += step;
                            }
                        },
                        _ => {}
                    }

                    offset += read_size;
                    scanned += read_size;

                    if scanned.is_multiple_of(progress_interval) {
                        shared.thread_scanned[ti].store(scanned, Ordering::Relaxed);
                        shared.thread_matches[ti].store(results.len(), Ordering::Relaxed);
                    }
                }

                shared.thread_scanned[ti].store(scanned, Ordering::Relaxed);
                shared.thread_matches[ti].store(results.len(), Ordering::Relaxed);
            }

            shared.thread_scanned[ti].store(scanned, Ordering::Relaxed);
            shared.thread_matches[ti].store(results.len(), Ordering::Relaxed);
            (ti, results)
        });

        handles.push(handle);
    }

    // Collect results
    let mut all_results = Vec::new();
    for handle in handles {
        if let Ok((_, mut r)) = handle.join() {
            all_results.append(&mut r);
        }
    }

    shared.is_done.store(true, Ordering::Relaxed);

    let elapsed = start.elapsed();
    if all_results.len() >= max_entries {
        all_results.truncate(max_entries);
        let _ = tx.send(ScanProgress::Capped(max_entries));
    }
    let _ = tx.send(ScanProgress::Complete { entries: all_results, elapsed });
}

pub fn scan_pointer_parallel(pid: i32, filter: ScanKind, tx: Sender<ScanProgress>, _placeholder: Arc<SharedScanProgress>) {
    let _ = tx.send(ScanProgress::Started);
    let start = std::time::Instant::now();

    let (target, range) = match filter {
        ScanKind::PointerScan { target, range } => (target, range),
        _ => return,
    };

    let maps_content = match std::fs::read_to_string(format!("/proc/{}/maps", pid)) {
        Ok(c) => c,
        Err(e) => {
            let hint = match e.raw_os_error() {
                Some(3) => " (process exited)",
                Some(13) => " (need same UID or root)",
                _ => "",
            };
            let _ = tx.send(ScanProgress::Error(format!("Cannot read /proc/{}/maps: {}{}", pid, e, hint)));
            return;
        }
    };
    let regions = parse_maps(&maps_content);
    let readable: Vec<MemoryRegion> = regions.into_iter()
        .filter(|r| r.perms.contains('r'))
        .collect();

    if readable.is_empty() {
        let _ = tx.send(ScanProgress::Complete { entries: vec![], elapsed: start.elapsed() });
        return;
    }

    let total_regions = readable.len();
    let raw_cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let num_threads = std::cmp::min(raw_cores, 8);
    let num_threads = std::cmp::min(num_threads, total_regions);

    let total_bytes: usize = readable.iter().map(|r| r.end - r.start).sum();
    let target_chunk = total_bytes.div_ceil(num_threads);
    let mut chunk_regions: Vec<Vec<usize>> = (0..num_threads).map(|_| vec![]).collect();
    {
        let mut ci = 0usize;
        let mut acc = 0usize;
        for (ri, r) in readable.iter().enumerate() {
            let sz = r.end - r.start;
            chunk_regions[ci].push(ri);
            acc += sz;
            if acc >= target_chunk && ci + 1 < num_threads {
                ci += 1;
                acc = 0;
            }
        }
    }
    chunk_regions.truncate(chunk_regions.iter().position(|c| c.is_empty()).unwrap_or(num_threads));
    let actual_threads = chunk_regions.len();

    let max_entries = 500_000;
    let per_thread_cap = max_entries / actual_threads + 1;

    let shared = Arc::new(SharedScanProgress::new(actual_threads));
    let _ = tx.send(ScanProgress::ProgressShared(shared.clone()));

    // Pre-compute region labels for context lookup
    let region_labels: Vec<(usize, usize, String)> = readable.iter().map(|r| {
        let label = if r.pathname.is_empty() || !r.pathname.starts_with('/') {
            format!("[{}]", r.pathname.trim_end_matches(" (deleted)"))
        } else {
            format!("{}+0x{:X}", r.pathname, 0usize)
        };
        (r.start, r.end, label)
    }).collect();
    let region_labels = Arc::new(region_labels);

    let readable = Arc::new(readable);
    let thread_totals: Vec<usize> = chunk_regions.iter().map(|indices| {
        indices.iter().map(|&ri| readable[ri].end - readable[ri].start).sum()
    }).collect();
    for (ti, total) in thread_totals.iter().enumerate() {
        shared.thread_total[ti].store(*total, Ordering::Relaxed);
    }

    // Helper: find region label for an address
    let ctx_fn = |addr: usize, labels: &[(usize, usize, String)]| -> String {
        for &(s, e, ref lbl) in labels {
            if addr >= s && addr < e {
                if lbl.is_empty() || lbl.starts_with('[') {
                    return format!("{}+0x{:X}", lbl, addr - s);
                }
                // lbl is like "/path/file+0x0", replace offset
                let base = lbl.rsplit_once("+0x").map(|(p, _)| p).unwrap_or(lbl);
                return format!("{}+0x{:X}", base, addr - s);
            }
        }
        String::new()
    };

    let mut handles = Vec::with_capacity(actual_threads);
    for (ti, indices) in chunk_regions.into_iter().enumerate() {
        if indices.is_empty() { continue; }

        let shared = shared.clone();
        let readable = readable.clone();
        let region_labels = region_labels.clone();

        let handle = std::thread::spawn(move || {
            let file = match File::open(format!("/proc/{}/mem", pid)) {
                Ok(f) => f,
                Err(_) => return (ti, vec![]),
            };

            let mut results: Vec<PoolEntry> = Vec::with_capacity(per_thread_cap.min(1000));
            let chunk_size = 65536usize;
            let mut scanned = 0usize;
            let progress_interval = chunk_size * 4;

            for &ri in &indices {
                if results.len() >= per_thread_cap { break; }

                let region = &readable[ri];
                let mut offset = 0usize;
                let region_size = region.end - region.start;

                while offset < region_size && results.len() < per_thread_cap {
                    let read_size = std::cmp::min(chunk_size, region_size - offset);
                    let mut buf = vec![0u8; read_size];

                    match file.read_at(&mut buf, (region.start + offset) as u64) {
                        Ok(n) if n >= 8 => {
                            for pos in (0..n - 7).step_by(8) {
                                let ptr_bytes: [u8; 8] = match buf[pos..pos + 8].try_into() {
                                    Ok(b) => b,
                                    Err(_) => continue,
                                };
                                let ptr_val = u64::from_ne_bytes(ptr_bytes) as usize;

                                let abs_diff = ptr_val.abs_diff(target);
                                if abs_diff <= range {
                                    let off = ptr_val as isize - target as isize;
                                    let sign = if off >= 0 { '+' } else { '-' };
                                    let abs_off = off.unsigned_abs();
                                    let display = format!("→ 0x{:X} ({}{})", ptr_val, sign, abs_off);
                                    let ptr_addr = region.start + offset + pos;
                                    let ctx_str = ctx_fn(ptr_addr, &region_labels);
                                    results.push(PoolEntry {
                                        address: ptr_addr,
                                        bytes: ptr_bytes.to_vec(),
                                        value_type: ValueType::U64,
                                        display_value: display,
                                        context: ctx_str,
                                    });
                                }

                                if results.len() >= per_thread_cap { break; }
                            }
                        },
                        _ => {}
                    }

                    offset += read_size;
                    scanned += read_size;

                    if scanned.is_multiple_of(progress_interval) {
                        shared.thread_scanned[ti].store(scanned, Ordering::Relaxed);
                        shared.thread_matches[ti].store(results.len(), Ordering::Relaxed);
                    }
                }

                shared.thread_scanned[ti].store(scanned, Ordering::Relaxed);
                shared.thread_matches[ti].store(results.len(), Ordering::Relaxed);
            }

            shared.thread_scanned[ti].store(scanned, Ordering::Relaxed);
            shared.thread_matches[ti].store(results.len(), Ordering::Relaxed);
            (ti, results)
        });

        handles.push(handle);
    }

    let mut all_results = Vec::new();
    for handle in handles {
        if let Ok((_, mut r)) = handle.join() {
            all_results.append(&mut r);
        }
    }

    shared.is_done.store(true, Ordering::Relaxed);
    let elapsed = start.elapsed();
    if all_results.len() >= max_entries {
        all_results.truncate(max_entries);
        let _ = tx.send(ScanProgress::Capped(max_entries));
    }
    let _ = tx.send(ScanProgress::Complete { entries: all_results, elapsed });
}

/// Follow a pointer chain: read u64 at `address`, add each offset, repeat.
/// Returns the final resolved address, or None if any step fails.
pub fn resolve_chain(pid: i32, address: usize, offsets: &[usize]) -> Option<usize> {
    use std::os::unix::fs::FileExt;
    let file = File::open(format!("/proc/{}/mem", pid)).ok()?;
    let mut current = address;
    for &off in offsets {
        let mut buf = [0u8; 8];
        file.read_at(&mut buf, current as u64).ok()?;
        current = u64::from_le_bytes(buf) as usize;
        current = current.wrapping_add(off);
    }
    Some(current)
}

pub fn scan_next(pid: i32, entries: Vec<PoolEntry>, filter: ScanKind, tx: Sender<ScanProgress>) {
    let _ = tx.send(ScanProgress::Started);
    let start = std::time::Instant::now();

    let file = match File::open(format!("/proc/{}/mem", pid)) {
        Ok(f) => f,
        Err(e) => {
            let hint = match e.raw_os_error() {
                Some(3) => " (process exited)",
                Some(13) => " (need same UID or root; try `sudo` or set /proc/sys/kernel/yama/ptrace_scope to 0)",
                _ => "",
            };
            let _ = tx.send(ScanProgress::Error(format!("Cannot open /proc/{}/mem: {}{}", pid, e, hint)));
            return;
        }
    };

    let total = entries.len();
    let mut results = Vec::with_capacity(total);

    for (i, entry) in entries.iter().enumerate() {
        let mut buf = vec![0u8; entry.bytes.len()];
        match file.read_at(&mut buf, entry.address as u64) {
            Ok(n) if n == entry.bytes.len()
                && compare_bytes(&buf, entry.value_type, &filter, Some(&entry.bytes)) => {
                    let display = format_value(&buf, entry.value_type);
                    results.push(PoolEntry {
                        address: entry.address,
                        bytes: buf,
                        value_type: entry.value_type,
                        display_value: display,
                        context: String::new(),
                    });
                },
            _ => {}
        }

        if i > 0 && i % 200 == 0 && total > 0 {
            let pct = std::cmp::min((i * 100 / total) as u8, 99);
            let _ = tx.send(ScanProgress::Progress {
                pct,
                found: results.len(),
                _total_regions: 1,
            });
        }
    }

    let elapsed = start.elapsed();
    let _ = tx.send(ScanProgress::Complete { entries: results, elapsed });
}
