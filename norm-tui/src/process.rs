use std::fs;
use crate::types::ProcessInfo;

pub fn list_processes() -> anyhow::Result<Vec<ProcessInfo>> {
    let mut processes = Vec::new();

    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        let path = entry.path();

        if !path.is_dir() {
            continue;
        }

        let pid_str = match path.file_name().and_then(|n| n.to_str()) {
            Some(s) => s.to_string(),
            None => continue,
        };

        let pid: i32 = match pid_str.parse() {
            Ok(p) => p,
            Err(_) => continue,
        };

        let stat_path = path.join("stat");
        let stat_content = match fs::read_to_string(&stat_path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let comm_start = match stat_content.find('(') {
            Some(i) => i + 1,
            None => continue,
        };
        let comm_end = match stat_content.rfind(')') {
            Some(i) => i,
            None => continue,
        };
        let comm = &stat_content[comm_start..comm_end];

        let rest = &stat_content[comm_end + 2..];
        let state = rest.chars().next().unwrap_or('?').to_string();

        processes.push(ProcessInfo {
            pid,
            name: comm.to_string(),
            state,
        });
    }

    processes.sort_by_key(|p| p.pid);
    Ok(processes)
}

pub fn filter_processes(processes: &[ProcessInfo], filter: &str) -> Vec<ProcessInfo> {
    if filter.is_empty() {
        return processes.to_vec();
    }
    let filter_lower = filter.to_lowercase();
    processes.iter()
        .filter(|p| {
            p.name.to_lowercase().contains(&filter_lower) ||
            p.pid.to_string().contains(&filter_lower)
        })
        .cloned()
        .collect()
}
