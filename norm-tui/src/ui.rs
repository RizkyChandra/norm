use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, List, ListItem, Paragraph, Clear},
};
use norm_tui::types::*;
use norm_tui::mem;
use crate::app::App;

pub fn draw(frame: &mut Frame, app: &App) {
    match app.mode {
        AppMode::ProcessSelect => draw_process_select(frame, app),
        AppMode::Main => draw_main(frame, app),
    }
}

fn draw_process_select(frame: &mut Frame, app: &App) {
    let size = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Min(0),
            Constraint::Length(1),
        ])
        .split(size);

    let title = Paragraph::new(Line::from(vec![
        Span::styled("memscan", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        Span::raw(" - Process Select"),
    ]));
    frame.render_widget(title, chunks[0]);

    let filter_text = format!(" Filter: {}█", app.process_filter);
    let filter_widget = Paragraph::new(Line::from(Span::raw(&filter_text)))
        .block(Block::default().borders(Borders::ALL).title("Search"));
    frame.render_widget(filter_widget, chunks[1]);

    let filtered = app.processes_filtered();
    let selected = app.selected_process.unwrap_or(0);
    let mut list_state = ratatui::widgets::ListState::default();
    list_state.select(Some(selected));
    frame.render_stateful_widget(
        List::new(filtered.iter().map(|p| {
            ListItem::new(format!(" {:<10} {:<30} {}", p.pid, p.name, p.state))
        }).collect::<Vec<_>>())
            .block(Block::default().borders(Borders::ALL).title("Processes"))
            .highlight_style(Style::default().bg(Color::Blue).fg(Color::White))
            .highlight_symbol("> "),
        chunks[2], &mut list_state,
    );

    let help = Paragraph::new(" Type to filter | ↑↓ navigate | Enter select | q quit")
        .style(Style::default().fg(Color::DarkGray));
    frame.render_widget(help, chunks[3]);
}

fn draw_main(frame: &mut Frame, app: &App) {
    let size = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(size);

    let top_bg = if app.process_dead { Color::Red } else { Color::Blue };
    let dead_tag = if app.process_dead { " ⚠DEAD" } else { "" };
    let top_text = format!(" memscan | PID: {} | {} | Pool: {} | Work: {} | Round:{}{}",
        app.pid.unwrap_or(0),
        app.process_name.as_deref().unwrap_or("N/A"),
        app.pool.len(),
        app.work_table.len(),
        app.scan_round, dead_tag,
    );
    let top_bar = Paragraph::new(Line::from(Span::raw(top_text)))
        .style(Style::default().fg(Color::White).bg(top_bg));
    frame.render_widget(top_bar, chunks[0]);

    let pool_pct = app.split_ratio;
    let mid = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(pool_pct as u16), Constraint::Percentage((100 - pool_pct) as u16)])
        .split(chunks[1]);

    draw_pool(frame, mid[0], app);
    draw_work_table(frame, mid[1], app);

    // Help line
    let help_text = if app.scan_wizard.step != ScanWizardStep::Inactive {
        match app.scan_wizard.step {
            ScanWizardStep::FirstValueType | ScanWizardStep::FirstRegionFilter
                | ScanWizardStep::FirstScanType
                | ScanWizardStep::NextRefineType => " ↑↓=navigate · Enter=confirm · Esc=cancel",
            _ => " Type value · Enter=confirm · Esc=cancel",
        }
    } else if app.scanning {
        if app.shared_progress.is_some() {
            " Esc=cancel scan (parallel)"
        } else {
            " Esc=cancel scan"
        }
    } else if app.edit_modal.is_some() {
        " ↑↓/Tab=navigate · Enter=save · Esc=cancel"
    } else if app.focus == FocusArea::Pool {
        " ↑↓=nav · PgUp/Dn=page · /=filter · Enter=copy · s=scan · n=ref · r=rescan · c=clear · p=ptr"
    } else {
        " ↑↓=nav · e=edit · f=freeze · d=del · a=add · Tab=switch · +/=resize · Ctrl+S=save · Ctrl+L=load"
    };
    let help_bar = Paragraph::new(Line::from(Span::raw(help_text)))
        .style(Style::default().fg(Color::Yellow).bg(Color::Black));
    frame.render_widget(help_bar, chunks[2]);

    let status_text = format!(" {} {}", 
        if app.scanning { format!("[Scanning {}%]", app.scan_progress_pct) } else { String::new() },
        app.status_message,
    );
    let status_bar = Paragraph::new(Line::from(Span::raw(&status_text)))
        .style(Style::default().fg(Color::White).bg(Color::DarkGray));
    frame.render_widget(status_bar, chunks[3]);

    if app.hex_viewer.is_some() {
        draw_hex_viewer(frame, app);
    }
    if app.patcher.is_some() {
        draw_patcher_popup(frame, app);
    }
    if app.show_help {
        draw_help_popup(frame, app);
    }
    if app.scan_wizard.step != ScanWizardStep::Inactive {
        draw_wizard_popup(frame, app);
    }
    if app.edit_modal.is_some() {
        draw_edit_modal(frame, app);
    }
}

fn draw_pool(frame: &mut Frame, area: Rect, app: &App) {
    // If scanning with parallel progress, show per-core status
    if app.scanning {
        if let Some(ref shared) = app.shared_progress {
            if !shared.thread_scanned.is_empty() {
                let mut lines: Vec<Line> = Vec::new();
                for (i, scanned) in shared.thread_scanned.iter().enumerate() {
                    let s = scanned.load(std::sync::atomic::Ordering::Relaxed);
                    let t = shared.thread_total[i].load(std::sync::atomic::Ordering::Relaxed);
                    let m = shared.thread_matches[i].load(std::sync::atomic::Ordering::Relaxed);
                    let pct = s.checked_mul(100).and_then(|v| v.checked_div(t)).unwrap_or(0);
                    let bar_w = 20usize;
                    let filled = std::cmp::min(pct, 100) as usize * bar_w / 100;
                    let bar: String = (0..bar_w).map(|j| if j < filled { '█' } else { '░' }).collect();
                    let mb_scanned = s as f64 / 1_048_576.0;
                    let mb_total = t as f64 / 1_048_576.0;
                    lines.push(Line::from(Span::raw(format!(" CPU{} {} {:3}%  {:5.1}/{:5.1} MB  {} hits", i, bar, pct, mb_scanned, mb_total, m))));
                }
                let total_scanned = shared.total_scanned() as f64 / 1_048_576.0;
                let total_bytes = shared.total_assigned() as f64 / 1_048_576.0;
                lines.push(Line::from(Span::raw(format!(" {:.1}/{} MB  |  {} matches total",
                    total_scanned, total_bytes as usize, shared.total_matches()))));
                let block = Block::default().borders(Borders::ALL).title(" POOL (Scanning) ");
                let paragraph = Paragraph::new(Text::from(lines)).block(block);
                frame.render_widget(paragraph, area);
                return;
            }
        }
        // Fallback: just show a simple scanning message
        let block = Block::default().borders(Borders::ALL).title(" POOL (Scanning) ");
        let paragraph = Paragraph::new(Text::from(vec![
            Line::from(Span::raw(" Starting scan...")),
        ])).block(block);
        frame.render_widget(paragraph, area);
        return;
    }

    let page = app.pool_page;
    let total_pages = app.pool_page_count();
    let entries = app.pool_page_entries();

    let filter_hint = if app.pool_filter_active {
        format!(" filter:{}█", app.pool_filter)
    } else if !app.pool_filter.is_empty() {
        format!(" filter:{}", app.pool_filter)
    } else { String::new() };
    let title = format!(" POOL (Pg {}/{} | {} hits{}) [s]sc [n]rf [r]re [c]clr",
        page + 1, total_pages, app.pool.len(), filter_hint);

    let items: Vec<ListItem> = entries.iter().map(|e| {
        let addr_str = format!("0x{:X}", e.address);
        let ctx = if e.context.is_empty() { String::new() } else { format!("  {}", e.context) };
        let line = format!(" {:<14} {:<16}{}", addr_str, e.display_value, ctx);
        let fg = if e.context.starts_with('/') { Color::Green }
            else if e.context.contains("[stack]") { Color::Red }
            else if e.context.contains("[heap]") || e.context.contains("[anon]") { Color::Blue }
            else if !e.context.is_empty() { Color::DarkGray }
            else { Color::White };
        ListItem::new(Line::from(Span::styled(line, Style::default().fg(fg))))
    }).collect();

    let selected = if app.focus == FocusArea::Pool { app.pool_selected } else { None };

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(Style::default().bg(Color::Blue).fg(Color::White))
        .highlight_symbol("> ");

    let mut list_state = ratatui::widgets::ListState::default();
    list_state.select(selected);
    frame.render_stateful_widget(list, area, &mut list_state);
}

fn draw_work_table(frame: &mut Frame, area: Rect, app: &App) {
    let title = format!(" WORK ({} ent) [e]dit [f]reeze [d]el [a]dd",
        app.work_table.len());

    let items: Vec<ListItem> = app.work_table.iter().map(|e| {
        let addr_str = format!("0x{:X}", e.address);
        let value_str = mem::format_value(&e.current_bytes, e.value_type);

        // Delta: compare current with previous read
        let delta_str = if e.prev_bytes.len() == e.current_bytes.len() && !e.prev_bytes.is_empty() {
            if e.prev_bytes == e.current_bytes {
                " —  ".to_string()
            } else {
                let old_v = mem::bytes_to_f64(&e.prev_bytes, e.value_type);
                let cur_v = mem::bytes_to_f64(&e.current_bytes, e.value_type);
                let diff = cur_v - old_v;
                if diff > 0.0 { format!(" ↑{}", diff as i64) }
                else if diff < 0.0 { format!(" ↓{}", (-diff) as i64) }
                else { " Δ  ".to_string() }
            }
        } else { " —  ".to_string() };

        // Status tags: freeze + pointer + group
        let status = {
            let mut s = String::new();
            if e.frozen {
                if app.freeze_tick { s.push_str("[F]"); } else { s.push_str("[f]"); }
            }
            if !e.pointer_chain_offsets.is_empty() { s.push_str("[P]"); }
            if !e.group.is_empty() { s.push_str(&format!("[{}]", e.group)); }
            s
        };

        let line = format!(" {:<8} {:<12} {:<10} {:<5} {}  {}", e.name, addr_str, value_str, e.value_type, delta_str, status);

        // Row color based on state
        let fg = if e.frozen {
            Color::Cyan
        } else if !e.pointer_chain_offsets.is_empty() {
            Color::Yellow
        } else {
            match e.row_color {
                RowColor::Green => Color::Green,
                RowColor::Red => Color::Red,
                RowColor::Cyan => Color::Cyan,
                RowColor::Yellow => Color::Yellow,
                RowColor::Default => {
                    // Auto-color based on delta
                    if delta_str.starts_with(" ↑") { Color::Green }
                    else if delta_str.starts_with(" ↓") { Color::Red }
                    else { Color::White }
                },
            }
        };

        ListItem::new(Line::from(Span::styled(line, Style::default().fg(fg))))
    }).collect();

    let selected = if app.focus == FocusArea::WorkTable { app.work_selected } else { None };

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(Style::default().bg(Color::Blue).fg(Color::White))
        .highlight_symbol("> ");

    let mut list_state = ratatui::widgets::ListState::default();
    list_state.select(selected);
    frame.render_stateful_widget(list, area, &mut list_state);
}

fn draw_patcher_popup(frame: &mut Frame, app: &App) {
    let state = match &app.patcher { Some(s) => s, None => return };
    let size = frame.area();
    let w = std::cmp::min(56, size.width.saturating_sub(4));
    let h = 10;
    let x = (size.width - w) / 2;
    let y = (size.height - h) / 2;
    let area = Rect::new(x, y, w, h);
    let clear_area = Rect::new(x - 1, y - 1, w + 2, h + 2);
    frame.render_widget(Clear, clear_area);

    let status = if state.active { "✓ applied" } else { " " };
    let lines = vec![
        Line::from(Span::raw("")),
        Line::from(Span::styled(format!(" Address: 0x{:X}", state.address), Style::default().fg(Color::Cyan))),
        Line::from(Span::raw(format!(" Patch:   {}█", state.buffer))),
        Line::from(Span::styled(format!(" Status:  {}", status), Style::default().fg(Color::Green))),
        Line::from(Span::raw("")),
        Line::from(Span::styled(" Type hex bytes (e.g. 90 90 90) · Enter=apply · Esc=cancel", Style::default().fg(Color::DarkGray))),
    ];
    let paragraph = Paragraph::new(Text::from(lines))
        .block(Block::default().borders(Borders::ALL).title(" Byte Patcher "))
        .style(Style::default().bg(Color::Black));
    frame.render_widget(paragraph, area);
}

fn draw_hex_viewer(frame: &mut Frame, app: &App) {
    let state = match &app.hex_viewer { Some(s) => s, None => return };
    let size = frame.area();
    let w = std::cmp::min(60, size.width.saturating_sub(4));
    let h = std::cmp::min(20, size.height.saturating_sub(2));
    let x = (size.width - w) / 2;
    let y = (size.height - h) / 2;
    let area = Rect::new(x, y, w, h);
    let clear_area = Rect::new(x - 1, y - 1, w + 2, h + 2);
    frame.render_widget(Clear, clear_area);

    let center = state.address as isize + state.scroll_offset;
    let read_start = (center - 64).max(0) as usize;
    let mut buf = vec![0u8; 128];
    let mut lines = vec![Line::from(Span::raw(""))];
    let file = std::fs::File::open(format!("/proc/{}/mem", state.pid));
    let marker = state.address;

    if let Ok(f) = file {
        use std::os::unix::fs::FileExt;
        if let Ok(n) = f.read_at(&mut buf, read_start as u64) {
            if n > 0 { buf.truncate(n); }
            for row in 0..8 {
                let base = row * 16;
                if base >= buf.len() { break; }
                let end = std::cmp::min(base + 16, buf.len());
                let addr = read_start + base;
                let rel = addr as isize - marker as isize;
                let offset_str = if rel >= 0 { format!(" +{:04X}", rel) } else { format!(" -{:04X}", -rel) };
                let hex_bytes: Vec<String> = buf[base..end].iter()
                    .enumerate().map(|(j, b)| {
                        if addr + j == marker { format!("[{:02X}]", b) } else { format!("{:02X} ", b) }
                    }).collect();
                let hex_line = hex_bytes.join(" ");
                let ascii: String = buf[base..end].iter().map(|b| {
                    if b.is_ascii_graphic() || *b == b' ' { *b as char } else { '.' }
                }).collect();
                let padded_hex = format!("{:<47}", hex_line);
                lines.push(Line::from(Span::raw(format!(" {}  {} │{}│", offset_str, padded_hex, ascii))));
            }
        }
    } else {
        lines.push(Line::from(Span::styled(" Cannot read process memory", Style::default().fg(Color::Red))));
    }

    lines.push(Line::from(Span::raw("")));
    lines.push(Line::from(Span::styled(
        " ↑↓ scroll · Esc close    [XX] = selected address",
        Style::default().fg(Color::DarkGray),
    )));

    let title = format!(" Hex View 0x{:X} ", marker);
    let paragraph = Paragraph::new(Text::from(lines))
        .block(Block::default().borders(Borders::ALL).title(title))
        .style(Style::default().bg(Color::Black));
    frame.render_widget(paragraph, area);
}

fn draw_help_popup(frame: &mut Frame, _app: &App) {
    let size = frame.area();
    let w = 54usize;
    let h = 24usize;
    let x = (size.width as usize - w) / 2;
    let y = (size.height as usize - h) / 2;
    let area = Rect::new(x as u16, y as u16, w as u16, h as u16);

    let clear_area = Rect::new(
        x.saturating_sub(1) as u16, y.saturating_sub(1) as u16,
        (w + 2) as u16, (h + 2) as u16,
    );
    frame.render_widget(Clear, clear_area);

    let text = Text::from(vec![
        Line::from(Span::styled(" Process Select:", Style::default().fg(Color::Cyan))),
        Line::from(Span::raw(" Type          Filter by name/PID")),
        Line::from(Span::raw(" ↑/↓           Navigate list")),
        Line::from(Span::raw(" Enter         Select process")),
        Line::from(Span::raw(" r             Re-attach last process")),
        Line::from(Span::raw(" q / Esc       Quit")),
        Line::from(Span::raw("")),
        Line::from(Span::styled(" Main — Pool:", Style::default().fg(Color::Cyan))),
        Line::from(Span::raw(" /             Filter pool entries")),
        Line::from(Span::raw(" ↑/↓ PgUp/Dn   Navigate / page")),
        Line::from(Span::raw(" Enter         Copy to work table")),
        Line::from(Span::raw(" s / n         Scan / refine")),
        Line::from(Span::raw(" p             Pointer scan on entry")),
        Line::from(Span::raw(" r / c         Re-scan / clear pool")),
        Line::from(Span::raw("")),
        Line::from(Span::styled(" Main — Work Table:", Style::default().fg(Color::Cyan))),
        Line::from(Span::raw(" e / f / d     Edit / freeze / delete")),
        Line::from(Span::raw(" v             Hex view entry address")),
        Line::from(Span::raw(" Ctrl+P        Byte patcher on entry")),
        Line::from(Span::raw(" a             Add blank entry")),
        Line::from(Span::raw(" + / -         Resize panes")),
        Line::from(Span::raw("")),
        Line::from(Span::styled(" Global:", Style::default().fg(Color::Cyan))),
        Line::from(Span::raw(" Tab           Switch focus panel")),
        Line::from(Span::raw(" F1            Toggle this help")),
        Line::from(Span::raw(" Ctrl+S/L      Save / load work table")),
        Line::from(Span::raw(" Ctrl+Z/Y      Undo / redo work table changes")),
        Line::from(Span::raw(" Ctrl+E        Export pool to CSV")),
        Line::from(Span::raw(" Esc / q       Cancel / go back")),
        Line::from(Span::styled(" Press any key to close", Style::default().fg(Color::DarkGray))),
    ]);

    let paragraph = Paragraph::new(text)
        .block(Block::default().borders(Borders::ALL).title(" Help "))
        .style(Style::default().bg(Color::Black));
    frame.render_widget(paragraph, area);
}

fn draw_wizard_popup(frame: &mut Frame, app: &App) {
    let size = frame.area();
    let w = std::cmp::min(56, size.width.saturating_sub(4));
    let h = std::cmp::min(16, size.height.saturating_sub(2));
    let x = (size.width - w) / 2;
    let y = (size.height - h) / 2;
    let area = Rect::new(x, y, w, h);

    let clear_area = Rect::new(x - 1, y - 1, w + 2, h + 2);
    frame.render_widget(Clear, clear_area);

    match app.scan_wizard.step {
        ScanWizardStep::FirstValueType => {
            let items: Vec<ListItem> = [
                "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f32", "f64",
            ].iter().enumerate().map(|(i, s)| {
                let prefix = if i == app.scan_wizard.selected { " > " } else { "   " };
                ListItem::new(format!("{}{}", prefix, s))
            }).collect();
            let list = List::new(items)
                .block(Block::default().borders(Borders::ALL).title(" Select Value Type "))
                .highlight_style(Style::default().bg(Color::Blue).fg(Color::White));
            let mut ls = ratatui::widgets::ListState::default();
            ls.select(Some(app.scan_wizard.selected));
            frame.render_stateful_widget(list, area, &mut ls);
        },
        ScanWizardStep::FirstRegionFilter => {
            let items: Vec<ListItem> = RegionFilter::all().iter().enumerate().map(|(i, f)| {
                let prefix = if i == app.scan_wizard.selected { " > " } else { "   " };
                ListItem::new(format!("{}{}", prefix, f.display()))
            }).collect();
            let list = List::new(items)
                .block(Block::default().borders(Borders::ALL).title(" Select Memory Region "))
                .highlight_style(Style::default().bg(Color::Blue).fg(Color::White));
            let mut ls = ratatui::widgets::ListState::default();
            ls.select(Some(app.scan_wizard.selected));
            frame.render_stateful_widget(list, area, &mut ls);
        },
        ScanWizardStep::FirstScanType => {
            let items: Vec<ListItem> = first_scan_types().iter().enumerate().map(|(i, t)| {
                let prefix = if i == app.scan_wizard.selected { " > " } else { "   " };
                ListItem::new(format!("{}{}", prefix, t.display()))
            }).collect();
            let list = List::new(items)
                .block(Block::default().borders(Borders::ALL).title(" Select Scan Type "))
                .highlight_style(Style::default().bg(Color::Blue).fg(Color::White));
            let mut ls = ratatui::widgets::ListState::default();
            ls.select(Some(app.scan_wizard.selected));
            frame.render_stateful_widget(list, area, &mut ls);
        },
        ScanWizardStep::NextRefineType => {
            let items: Vec<ListItem> = next_scan_types().iter().enumerate().map(|(i, t)| {
                let prefix = if i == app.scan_wizard.selected { " > " } else { "   " };
                ListItem::new(format!("{}{}", prefix, t.display()))
            }).collect();
            let list = List::new(items)
                .block(Block::default().borders(Borders::ALL).title(" Select Refinement Type "))
                .highlight_style(Style::default().bg(Color::Blue).fg(Color::White));
            let mut ls = ratatui::widgets::ListState::default();
            ls.select(Some(app.scan_wizard.selected));
            frame.render_stateful_widget(list, area, &mut ls);
        },
        ScanWizardStep::FirstInput | ScanWizardStep::NextInput => {
            let is_first = matches!(app.scan_wizard.step, ScanWizardStep::FirstInput);
            let scan_label = if is_first { "First Scan" } else { "Refinement" };
            let input_text = format!("> {}█", app.scan_wizard.buffer);
            let paragraph = Paragraph::new(Text::from(vec![
                Line::from(Span::raw("")),
                Line::from(Span::styled(format!(" {} ", app.scan_wizard.scan_type.display()),
                    Style::default().fg(Color::Cyan))),
                Line::from(Span::raw("")),
                Line::from(Span::raw(&input_text)),
            ])).block(Block::default().borders(Borders::ALL).title(format!(" {} - Enter Value ", scan_label)))
                .style(Style::default().bg(Color::Black));
            frame.render_widget(paragraph, area);
        },
        ScanWizardStep::FirstInputSecond | ScanWizardStep::NextInputSecond => {
            let is_first = matches!(app.scan_wizard.step, ScanWizardStep::FirstInputSecond);
            let scan_label = if is_first { "First Scan" } else { "Refinement" };
            let input_text = format!("> {}█", app.scan_wizard.buffer);
            let paragraph = Paragraph::new(Text::from(vec![
                Line::from(Span::raw("")),
                Line::from(Span::styled(format!(" {} ", app.scan_wizard.scan_type.display()),
                    Style::default().fg(Color::Cyan))),
                Line::from(Span::styled(format!(" min: {}", app.scan_wizard.val1),
                    Style::default().fg(Color::DarkGray))),
                Line::from(Span::raw("")),
                Line::from(Span::styled(" max:", Style::default().fg(Color::DarkGray))),
                Line::from(Span::raw(&input_text)),
            ])).block(Block::default().borders(Borders::ALL).title(format!(" {} - Enter Max Value ", scan_label)))
                .style(Style::default().bg(Color::Black));
            frame.render_widget(paragraph, area);
        },
        ScanWizardStep::Inactive => {},
    }
}

fn draw_edit_modal(frame: &mut Frame, app: &App) {
    let size = frame.area();
    let popup_width = std::cmp::min(60, size.width.saturating_sub(4));
    let popup_height = 16;
    let popup_x = (size.width.saturating_sub(popup_width)) / 2;
    let popup_y = (size.height.saturating_sub(popup_height)) / 2;

    let popup_area = Rect::new(popup_x, popup_y, popup_width, popup_height);

    let clear_area = Rect::new(
        popup_x.saturating_sub(1),
        popup_y.saturating_sub(1),
        popup_width + 2,
        popup_height + 2,
    );
    frame.render_widget(Clear, clear_area);

    let modal = match &app.edit_modal {
        Some(m) => m,
        None => return,
    };

    let fields = [
        format!(" Name:        {}", modal.name),
        format!(" Description: {}", modal.description),
        format!(" Address:     0x{}", modal.address.trim_start_matches("0x")),
        format!(" Type:        {}", modal.value_type),
        format!(" {:<13} {}", if modal.hex_mode { "Value(hex):" } else { "Value:" }, modal.value),
        format!(" Freeze:      {}", if modal.freeze { "✓" } else { " " }),
        format!(" Group:       {}", modal.group),
        format!(" Color:       {}", modal.row_color.display()),
    ];

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(Span::raw("")));

    for (i, field) in fields.iter().enumerate() {
        let style = if i == modal.selected_field {
            Style::default().bg(Color::DarkGray).fg(Color::Yellow)
        } else {
            Style::default()
        };
        lines.push(Line::from(Span::styled(field, style)));
    }

    lines.push(Line::from(Span::raw("")));
    lines.push(Line::from(Span::styled(
        " ↑↓ or Tab: navigate | Enter: save | Esc: cancel",
        Style::default().fg(Color::DarkGray),
    )));

    let paragraph = Paragraph::new(Text::from(lines))
        .block(Block::default().borders(Borders::ALL).title(" Edit Entry "))
        .style(Style::default().bg(Color::Black));

    frame.render_widget(paragraph, popup_area);
}
