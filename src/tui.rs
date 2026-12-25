use crate::{app::App, bio::{self, Backend, Enrollment, Identification}, worker};
use anyhow::{ensure, Result};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};
use std::io::{self, IsTerminal, Stdout};

type Screen = Terminal<CrosstermBackend<Stdout>>;
const ACCENT: Color = Color::Cyan;

struct ScreenGuard { screen: Screen }
impl ScreenGuard {
    fn open() -> Result<Self> {
        ensure!(io::stdin().is_terminal() && io::stdout().is_terminal(), "TUI requires an interactive terminal; use lazybio list for scripts");
        enable_raw_mode()?;
        let opened = (|| -> Result<Screen> {
            let mut out = io::stdout(); execute!(out, EnterAlternateScreen)?;
            let mut terminal = Terminal::new(CrosstermBackend::new(out))?;
            terminal.hide_cursor()?; Ok(terminal)
        })();
        match opened {
            Ok(screen) => Ok(Self { screen }),
            Err(e) => { let _ = execute!(io::stdout(), LeaveAlternateScreen); let _ = disable_raw_mode(); Err(e) }
        }
    }
}
impl Drop for ScreenGuard {
    fn drop(&mut self) {
        let _ = self.screen.show_cursor();
        let _ = execute!(self.screen.backend_mut(), LeaveAlternateScreen);
        let _ = disable_raw_mode();
    }
}

fn bordered(title: &str, active: bool) -> Block<'_> {
    Block::default().title(title).borders(Borders::ALL)
        .border_style(Style::default().fg(if active { ACCENT } else { Color::DarkGray }))
}

fn draw(frame: &mut Frame<'_>, app: &App, modal: Option<(&str, &str)>) {
    let area = frame.area();
    if area.width < 42 || area.height < 12 {
        frame.render_widget(Paragraph::new("Resize terminal to at least 42 × 12. q quits."), area);
        return;
    }
    let sections = Layout::default().direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(6), Constraint::Length(3), Constraint::Length(2)])
        .split(area);
    let heading = if app.demo { " lazybio  /  DEMO — no hardware access" } else { " lazybio  /  Windows fingerprint manager" };
    frame.render_widget(Paragraph::new(Line::from(vec![Span::styled(heading, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))])), sections[0]);
    let columns = Layout::default().direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(34), Constraint::Percentage(66)]).split(sections[1]);
    let mut device_state = ListState::default();
    device_state.select((!app.readers.is_empty()).then_some(app.selected_reader));
    let devices: Vec<ListItem> = app.readers.iter().map(|reader| {
        let count = match &reader.slots { Ok(slots) => format!("{}",slots.len()), Err(_) => "?".into() };
        ListItem::new(format!("[{}] {} ({})", reader.unit.id, reader.unit.title(), count))
    }).collect();
    frame.render_stateful_widget(List::new(devices)
        .block(bordered(" Readers ", app.reader_focus))
        .highlight_symbol("› ").highlight_style(Style::default().fg(Color::Black).bg(ACCENT)), columns[0], &mut device_state);
    let right = Layout::default().direction(Direction::Vertical)
        .constraints([Constraint::Min(3), Constraint::Length(4)]).split(columns[1]);
    match app.reader() {
        Some(reader) => {
            match &reader.slots {
                Ok(slots) if !slots.is_empty() => {
                    let entries: Vec<ListItem> = slots.iter().map(|&slot| {
                        ListItem::new(format!("{slot:>3}  {}  [0x{slot:02X}]", app.labels.name(&reader.unit,slot)))
                    }).collect();
                    let mut state = ListState::default(); state.select(Some(app.selected_slot));
                    frame.render_stateful_widget(List::new(entries).block(bordered(" Enrolled subtypes ", !app.reader_focus))
                        .highlight_style(Style::default().fg(Color::Black).bg(ACCENT)).highlight_symbol("› "), right[0], &mut state);
                }
                Ok(_) => frame.render_widget(Paragraph::new("No enrolled fingerprints. Press a to add.")
                    .block(bordered(" Enrollments ", !app.reader_focus)).wrap(Wrap { trim: true }), right[0]),
                Err(err) => frame.render_widget(Paragraph::new(err.as_str()).style(Style::default().fg(Color::Yellow))
                    .block(bordered(" Cannot enumerate ", !app.reader_focus)).wrap(Wrap { trim: true }), right[0]),
            }
            let details = if let Some((_,slot)) = app.target() {
                format!("{} / firmware {}\nSubtype {slot} · ANSI hint: {} (test to confirm)", reader.unit.manufacturer, reader.unit.firmware, bio::slot_name(slot))
            } else { format!("{} / firmware {}\n{}", reader.unit.manufacturer, reader.unit.firmware, reader.unit.model) };
            frame.render_widget(Paragraph::new(details).block(bordered(" Details ", false)).wrap(Wrap { trim: true }), right[1]);
        }
        None => frame.render_widget(Paragraph::new("No system-pool readers found. Press r to refresh.")
            .block(bordered(" Enrollments ", true)).wrap(Wrap { trim: true }), columns[1]),
    }
    frame.render_widget(Paragraph::new(app.status.as_str()).block(bordered(" Status ", false)).wrap(Wrap { trim: true }), sections[2]);
    frame.render_widget(Paragraph::new(" Tab focus   ↑↓/jk move   t identify   T continuous   a add   e rename\n d delete    r refresh    ? help   q quit").style(Style::default().fg(Color::Gray)), sections[3]);
    if let Some((title, body)) = modal {
        let w = area.width.saturating_sub(4).min(76);
        let h = area.height.saturating_sub(2).min(15);
        let rect = Rect::new(area.x+(area.width-w)/2, area.y+(area.height-h)/2, w, h);
        frame.render_widget(Clear, rect);
        frame.render_widget(Paragraph::new(body).block(bordered(title,true)).wrap(Wrap { trim: false }), rect);
    }
}

fn prompt(screen: &mut Screen, app: &App, title: &str, help: &str, initial: &str) -> Result<Option<String>> {
    let mut input = initial.to_string();
    loop {
        let body = format!("{help}\n\n> {input}_\n\nEnter confirm · Esc cancel");
        screen.draw(|frame| draw(frame, app, Some((title,&body))))?;
        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Release { continue; }
            if worker::cancel_key(key) { return Ok(None); }
            match key.code {
                KeyCode::Enter => return Ok(Some(input)),
                KeyCode::Backspace => { input.pop(); }
                KeyCode::Char(c) if !c.is_control() && !key.modifiers.contains(KeyModifiers::CONTROL) && input.chars().count() < 80 => input.push(c),
                _ => (),
            }
        }
    }
}

fn notice(screen: &mut Screen, app: &App, title: &str, body: &str) -> Result<()> {
    loop {
        screen.draw(|frame| draw(frame,app,Some((title,body))))?;
        if let Event::Key(key)=event::read()? {
            if key.kind != KeyEventKind::Release && matches!(key.code,KeyCode::Enter | KeyCode::Esc) { return Ok(()); }
        }
    }
}

fn add_fingerprint(screen: &mut Screen, app: &mut App, backend: &dyn Backend) -> Result<()> {
    let unit = app.reader().ok_or_else(|| anyhow::anyhow!("Select a reader first."))?.unit.clone();
    app.refresh(backend);
    let reader = app.reader().filter(|r| r.unit == unit)
        .ok_or_else(|| anyhow::anyhow!("Reader changed. Select the reader and try again."))?;
    ensure!(!unit.instance.is_empty(), "This reader cannot store local names.");
    let existing = reader.slots.as_ref().map_err(|error| anyhow::anyhow!("{error}"))?.clone();
    let slot = bio::ENROLLABLE.into_iter().find(|s| !existing.contains(s))
        .ok_or_else(|| anyhow::anyhow!("No free fingerprint slots on this reader."))?;
    let Some(input) = prompt(screen,app," Add fingerprint ","Enter a unique name for this fingerprint.","")? else { return Ok(()); };
    let name = input.trim();
    ensure!(!name.is_empty(), "Enter a fingerprint name.");
    let folded = name.to_lowercase();
    ensure!(!existing.iter().any(|&s| app.labels.name(&unit,s).to_lowercase() == folded),
        "That name is already in use on this reader.");

    #[cfg(windows)]
    let outcome = if !app.demo {
        screen.draw(|frame| draw(frame,app,Some((" Enrolling ","Use the fingerprint console. Press Esc there to stop."))))?;
        crate::capture::run(&["enroll",&unit.id.to_string(),&slot.to_string()])
    } else {
        run_busy(screen,app," Enrolling ",|control| backend.enroll(&unit,slot,control))
    };
    #[cfg(not(windows))]
    let outcome = run_busy(screen,app," Enrolling ",|control| backend.enroll(&unit,slot,control));

    app.refresh(backend);
    if matches!(outcome?, Enrollment::Existing) {
        anyhow::bail!("Windows already knows this fingerprint. No new entry was created. Press t to identify it.");
    }
    let mut retries = 0;
    let saved = loop {
        let reader = app.readers.iter().find(|r| r.unit == unit)
            .ok_or_else(|| anyhow::anyhow!("Enrollment reported success, but the reader is unavailable. Press r to refresh."))?;
        let slots = reader.slots.as_ref().map_err(|error| anyhow::anyhow!("Cannot verify enrollment: {error}"))?;
        // Some readers expose a device-specific subtype instead of the requested one.
        let mut added = slots.iter().copied().filter(|s| !existing.contains(s));
        if slots.contains(&slot) { break slot; }
        if let Some(actual) = added.next() {
            ensure!(added.next().is_none(), "Multiple new entries found. Use t to identify the new finger, then e to name it.");
            break actual;
        }
        ensure!(retries < 3, "Windows reported success but listed no new fingerprint. Press r to refresh or t to identify it.");
        retries += 1;
        std::thread::sleep(std::time::Duration::from_millis(200));
        app.refresh(backend);
    };
    app.select_match(unit.id,saved);
    app.labels.set(&unit,saved,name)
        .map_err(|error| anyhow::anyhow!("Fingerprint saved, but naming failed: {error:#}. Press e to retry."))?;
    app.status = format!("Added {name}.");
    Ok(())
}

fn run_busy<T, F>(screen: &mut Screen, app: &App, title: &str, job: F) -> Result<T>
where T: Send, F: FnOnce(&bio::Control) -> Result<T> + Send {
    worker::run(job, |message| {
        let body = format!("{message}\n\nEsc or Ctrl+C requests cancellation.");
        screen.draw(|frame| draw(frame,app,Some((title,&body))))?;
        Ok(())
    })
}

fn identify(screen: &mut Screen, app: &App, backend: &dyn Backend, continuous: bool, last: Option<&str>) -> Result<Identification> {
    let title = if continuous { " Identify continuously " } else { " Identify " };
    #[cfg(windows)]
    if !app.demo {
        screen.draw(|frame| draw(frame,app,Some((title,"Use the fingerprint console. Press Esc there to stop."))))?;
        let args: &[&str] = if continuous { &["identify","--repeat"] } else { &["identify"] };
        return match crate::capture::run(args)? {
            Some((unit,slot)) => Ok(Identification::Matched {unit,slot}),
            None => anyhow::bail!("Operation cancelled"),
        };
    }
    worker::run(|control| backend.identify(control), |message| {
        let body = match last {
            Some(result) => format!("Last result: {result}\n\n{message}\n\nEsc or Ctrl+C requests cancellation."),
            None => format!("{message}\n\nEsc or Ctrl+C requests cancellation."),
        };
        screen.draw(|frame| draw(frame,app,Some((title,&body))))?;
        Ok(())
    })
}

pub fn run(backend: &dyn Backend, mut app: App) -> Result<()> {
    let mut guard = ScreenGuard::open()?;
    let screen = &mut guard.screen;
    app.refresh(backend);
    loop {
        screen.draw(|frame| draw(frame,&app,None))?;
        let Event::Key(key) = event::read()? else { continue; };
        if key.kind == KeyEventKind::Release { continue; }
        if worker::cancel_key(key) || key.code == KeyCode::Char('q') { break; }
        match key.code {
            KeyCode::Tab | KeyCode::BackTab => app.reader_focus = !app.reader_focus,
            KeyCode::Left | KeyCode::Char('h') => app.reader_focus = true,
            KeyCode::Right | KeyCode::Char('l') => app.reader_focus = false,
            KeyCode::Up | KeyCode::Char('k') => app.move_selection(-1),
            KeyCode::Down | KeyCode::Char('j') => app.move_selection(1),
            KeyCode::Char('r') | KeyCode::F(5) => app.refresh(backend),
            KeyCode::Char('?') => notice(screen,&app," Help ","Tab / h / l   Switch panel\nUp / Down / j / k   Move\nt   Identify until first current-account match\nShift+T   Identify continuously until Esc or Ctrl+C\na   Name and enroll a new fingerprint\ne   Edit local label only\nd   Delete selected subtype (confirmation required)\nr   Reload from Windows\nq / Esc   Quit\n\nAPI may not expose every physical template.\nPress Enter or Esc to close.")?,
            KeyCode::Char('t') | KeyCode::Char('T') => {
                let continuous = key.code == KeyCode::Char('T');
                let mut last = None;
                loop {
                    match identify(screen, &app, backend, continuous, last.as_deref()) {
                        Ok(Identification::Matched {unit,slot}) => {
                            app.refresh(backend);
                            app.select_match(unit,slot);
                            let name = app.readers.iter().find(|r| r.unit.id == unit)
                                .map(|r| app.labels.name(&r.unit,slot)).unwrap_or_else(|| format!("Slot {slot}"));
                            let prefix = if continuous && !app.demo { "Stopped. Last match" } else { "MATCH" };
                            last = Some(format!("{prefix}: {name} · reader {unit}, subtype {slot} (0x{slot:02X})"));
                            app.status = last.clone().unwrap();
                            if !continuous || !app.demo { break; }
                        }
                        Ok(Identification::NoMatch) => {
                            last = Some("NO MATCH: not recognized by WinBio".into());
                            app.status = last.clone().unwrap();
                        }
                        Ok(Identification::BadCapture(code)) => {
                            last = Some(format!("BAD CAPTURE: {} ({code})",bio::reject_hint(code)));
                            app.status = last.clone().unwrap();
                        }
                        Ok(Identification::OtherAccount) => {
                            last = Some("MATCH: not this Windows account. No identity data displayed.".into());
                            app.status = last.clone().unwrap();
                        }
                        Err(error) => {
                            app.status = if format!("{error:#}").contains("Operation cancelled") {
                                "Identification cancelled.".into()
                            } else { format!("{error:#}") };
                            break;
                        }
                    }
                }
            }
            KeyCode::Char('a') => {
                if let Err(error) = add_fingerprint(screen,&mut app,backend) {
                    app.status = format!("{error:#}");
                    notice(screen,&app," Add fingerprint ",&format!("{}\n\nPress Enter or Esc to close.",app.status))?;
                }
            }
            KeyCode::Char('e') => {
                let Some((unit,slot))=app.target() else { app.status="Select an enrolled subtype first.".into(); continue; };
                let initial=app.labels.get(&unit,slot).unwrap_or("").to_string();
                if let Some(value)=prompt(screen,&app," Rename local label ","Only changes lazybio's local label. Leave empty to reset.",&initial)? {
                    app.status=match app.labels.set(&unit,slot,&value) {
                        Ok(()) => "Local label saved.".into(), Err(e) => format!("{e:#}")
                    };
                }
            }
            KeyCode::Char('d') => {
                let Some((unit,slot))=app.target() else { app.status="Select an enrolled subtype first.".into(); continue; };
                if let Err(e)=bio::validate_delete(slot) { app.status=format!("{e:#}"); continue; }
                let help=format!("Permanently remove '{}' (reader {}, subtype {slot}) from Windows? Keep your PIN/password available. Type DELETE.",app.labels.name(&unit,slot),unit.id);
                if prompt(screen,&app," Confirm deletion ",&help,"")?.as_deref()==Some("DELETE") {
                    let result=backend.delete(&unit,slot);
                    app.refresh(backend);
                    app.status=match result {
                        Ok(()) => match app.labels.remove(&unit,slot) {
                            Ok(()) => format!("Deleted subtype {slot} from reader {}.",unit.id),
                            Err(e) => format!("Deleted in Windows, label cleanup failed: {e:#}"),
                        },
                        Err(e) => format!("Deletion failed: {e:#}"),
                    };
                } else { app.status="Deletion cancelled.".into(); }
            }
            _ => (),
        }
    }
    Ok(())
}
