use norm_tui::types;
use norm_tui::process;
use norm_tui::config;

mod app;
mod ui;

use std::io;
use std::time::Duration;
use crossterm::{
    event::{self, Event, KeyCode, MouseEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use crate::app::App;

fn main() -> anyhow::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, crossterm::event::EnableMouseCapture)?;

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let cfg = config::Config::load();
    let mut app = App::with_config(&cfg);

    // Parse CLI args
    let args: Vec<String> = std::env::args().collect();
    let mut auto_pid: Option<i32> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--pid" => { i += 1; if i < args.len() { auto_pid = args[i].parse().ok(); } },
            "-n" | "--name" => { i += 1; if i < args.len() { auto_pid = Some(-1); } },
            _ => {},
        }
        i += 1;
    }

    // Refresh process list initially
    match process::list_processes() {
        Ok(procs) => {
            app.processes = procs;
            if let Some(pid) = auto_pid {
                let target = if pid == -1 {
                    // --name mode: look for the next arg in the process name
                    let name_idx = args.iter().position(|a| a == "-n" || a == "--name").unwrap_or(0) + 1;
                    args.get(name_idx).and_then(|name| app.processes.iter().find(|p| p.name.contains(name))).map(|p| p.pid)
                } else {
                    Some(pid)
                };
                if let Some(real_pid) = target {
                    if let Some(proc) = app.processes.iter().find(|p| p.pid == real_pid) {
                        app.last_pid = Some(proc.pid);
                        app.last_pname = Some(proc.name.clone());
                        app.pid = Some(proc.pid);
                        app.process_name = Some(proc.name.clone());
                        app.mode = types::AppMode::Main;
                        app.set_status(format!("Auto-attached to {} (PID {})", proc.name, proc.pid));
                    }
                }
            }
        },
        Err(e) => app.set_status(format!("Failed to list processes: {}", e)),
    }

    let tick_rate = Duration::from_millis(50);

    loop {
        // Check scan progress
        app.check_scan_progress();

        // Update work table values (instant refresh)
        app.update_work_values();

        // Auto-refresh pool values (throttled to every 2s)
        app.refresh_pool_values();

        // Freeze values
        app.freeze_work_values();

        // Refresh process list in process select mode
        if app.mode == types::AppMode::ProcessSelect {
            let now = std::time::Instant::now();
            if now.duration_since(app.last_process_refresh) > Duration::from_secs(2) {
                if let Ok(procs) = process::list_processes() {
                    app.processes = procs;
                }
                app.last_process_refresh = now;
            }
        }

        // Draw
        terminal.draw(|f| ui::draw(f, &app))?;

        // Handle input
        if event::poll(tick_rate)? {
            match event::read()? {
                Event::Key(key) => {
                    let ctrl = crossterm::event::KeyModifiers::CONTROL;
                    if key.code == KeyCode::Char('c') && key.modifiers == ctrl {
                        app.should_quit = true;
                    } else if key.code == KeyCode::Char('s') && key.modifiers == ctrl {
                        app.save_work();
                    } else if key.code == KeyCode::Char('l') && key.modifiers == ctrl {
                        app.load_work();
                    } else if key.code == KeyCode::Char('z') && key.modifiers == ctrl {
                        app.undo();
                    } else if key.code == KeyCode::Char('y') && key.modifiers == ctrl {
                        app.redo();
                    } else if key.code == KeyCode::Char('p') && key.modifiers == ctrl {
                        let addr = app.work_selected.and_then(|i| app.work_table.get(i)).map(|e| e.address);
                        let pid = app.pid;
                        if let (Some(a), Some(p)) = (addr, pid) {
                            let mut buf = vec![0u8; 16];
                            if let Ok(f) = std::fs::File::open(format!("/proc/{}/mem", p)) {
                                use std::os::unix::fs::FileExt;
                                let _ = f.read_at(&mut buf, a as u64);
                            }
                            let hex: String = buf.iter().map(|b| format!("{:02X} ", b)).collect();
                            app.patcher = Some(types::PatchState {
                                address: a, pid: p,
                                original: buf.clone(),
                                patch: buf,
                                buffer: hex.trim().to_string(),
                                active: false,
                            });
                        }
                    } else {
                        app.handle_key(key);
                    }
                },
                Event::Mouse(m) => {
                    match m.kind {
                        MouseEventKind::ScrollDown => app.handle_key(crossterm::event::KeyEvent::new(KeyCode::Down, crossterm::event::KeyModifiers::NONE)),
                        MouseEventKind::ScrollUp => app.handle_key(crossterm::event::KeyEvent::new(KeyCode::Up, crossterm::event::KeyModifiers::NONE)),
                        _ => {},
                    }
                },
                Event::Resize(_, _) => {},
                _ => {},
            }
        }

        if app.should_quit {
            break;
        }
    }

    // Save config
    {
        let cfg = config::Config {
            default_value_type: types::ValueType::I32.to_string(),
            pool_page_size: app.pool_page_size,
            max_pool_entries: 500000,
            max_work_entries: 1000,
            auto_refresh_interval: 2.0,
            split_ratio: app.split_ratio,
            thread_cap: 8,
        };
        cfg.save();
    }

    // Cleanup
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen, crossterm::event::DisableMouseCapture)?;
    terminal.show_cursor()?;

    Ok(())
}
