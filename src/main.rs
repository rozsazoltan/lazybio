mod app;
mod bio;
#[cfg(windows)]
mod capture;
mod labels;
mod tui;
mod worker;

use anyhow::{anyhow, ensure, Result};
use bio::{Backend, Enrollment, Identification, Unit};
use clap::{Parser, Subcommand};
use labels::Labels;
use std::io::{self, IsTerminal, Write};

#[derive(Parser)]
#[command(name = "lazybio", version = option_env!("LAZYBIO_RELEASE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")), about = "Keyboard-first Windows fingerprint manager")]
struct Cli {
    /// Use a virtual reader. Never accesses hardware or writes real labels.
    #[arg(long, global = true)]
    demo: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    #[cfg(windows)]
    #[command(hide = true)]
    Capture {
        directory: std::path::PathBuf,
        #[command(subcommand)]
        action: capture::Action,
    },
    /// List current-account enrolled fingerprint subtypes.
    List,
    /// List Windows system-pool fingerprint readers.
    Readers,
    /// Identify the finger touching any available reader.
    #[command(alias = "identify")]
    Test {
        /// Keep testing until Esc or Ctrl+C.
        #[arg(long)]
        repeat: bool,
    },
    /// Add a fingerprint to an unused standard slot.
    #[command(alias = "add")]
    Enroll { unit: u32, #[arg(value_parser = bio::parse_slot)] slot: u8 },
    /// Change lazybio's local label (not biometric data).
    Rename { unit: u32, #[arg(value_parser = bio::parse_slot)] slot: u8, label: String },
    /// Delete one fingerprint subtype from Windows.
    Delete {
        unit: u32,
        #[arg(value_parser = bio::parse_slot)] slot: u8,
        /// Confirm permanent deletion without an interactive prompt.
        #[arg(long)]
        yes: bool,
    },
}

fn backend(demo: bool) -> Result<Box<dyn Backend>> {
    if demo { return Ok(Box::new(bio::Demo::new())); }
    #[cfg(windows)]
    { Ok(Box::new(bio::WindowsBio::new())) }
    #[cfg(not(windows))]
    { Err(anyhow!("Windows WinBio is required. Run with --demo for simulation.")) }
}

fn find_unit(backend: &dyn Backend, id: u32) -> Result<Unit> {
    backend.units()?.into_iter().find(|u| u.id == id).ok_or_else(|| anyhow!("Reader {id} not found"))
}

fn list(backend: &dyn Backend, labels: &Labels) -> Result<()> {
    let units = backend.units()?;
    if units.is_empty() { println!("No system-pool fingerprint readers found."); return Ok(()); }
    let mut failed = false;
    for unit in units {
        println!("Reader {}: {}",unit.id,unit.title());
        match backend.slots(&unit) {
            Ok(slots) if slots.is_empty() => println!("  No enrolled subtypes."),
            Ok(slots) => for slot in slots {
                println!("  {:>3}  {:<24}  (0x{:02X}; ANSI hint: {})",slot,labels.name(&unit,slot),slot,bio::slot_name(slot));
            },
            Err(e) => { failed=true; eprintln!("  Cannot enumerate: {e:#}"); }
        }
    }
    ensure!(!failed,"One or more readers could not be enumerated");
    Ok(())
}

struct RawMode;
impl RawMode {
    fn new() -> Result<Self> {
        ensure!(io::stdin().is_terminal() && io::stdout().is_terminal(),"Capture requires an interactive foreground terminal");
        crossterm::terminal::enable_raw_mode()?; Ok(Self)
    }
}
impl Drop for RawMode { fn drop(&mut self) { let _=crossterm::terminal::disable_raw_mode(); } }

fn run_capture<T,F>(job:F)->Result<T>
where T:Send,F:FnOnce(&bio::Control)->Result<T>+Send {
    let _raw=RawMode::new()?;
    capture_raw(job).map(|(value,_)| value)
}

fn capture_raw<T,F>(job:F)->Result<(T,bool)>
where T:Send,F:FnOnce(&bio::Control)->Result<T>+Send {
    let mut last=String::new();
    worker::run_with_cancel(job,|message| {
        if message != last {
            print!("{message}\r\n"); io::stdout().flush()?; last=message.to_string();
        }
        Ok(())
    })
}

fn test(backend:&dyn Backend,labels:&Labels,repeat:bool,until_match:bool)->Result<Option<(u32,u8)>> {
    let mut matched = None;
    loop {
        let raw=RawMode::new()?;
        let result = capture_raw(|control| backend.identify(control));
        drop(raw);
        let (outcome, stopped) = match result {
            Ok(value) => value,
            Err(e) if format!("{e:#}").contains("Operation cancelled") => {
                println!("Cancelled.");
                return Ok(matched);
            }
            Err(e) => return Err(e),
        };
        match outcome {
            Identification::Matched{unit,slot} => {
                let name=find_unit(backend,unit).ok().map(|u| labels.name(&u,slot)).unwrap_or_else(||format!("Slot {slot}"));
                println!("MATCH: {name} | reader {unit} | subtype {slot} (0x{slot:02X})");
                matched = Some((unit,slot));
            }
            Identification::NoMatch => println!("NO MATCH"),
            Identification::BadCapture(code)=>println!("BAD CAPTURE: {} ({code})",bio::reject_hint(code)),
            Identification::OtherAccount=>println!("MATCH: not this Windows account"),
        }
        if stopped || (!repeat && (!until_match || matched.is_some())) { return Ok(matched); }
        println!("Lift your finger, then touch again. Esc cancels.");
        let _raw=RawMode::new()?;
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

fn main_result()->Result<()> {
    let cli=Cli::parse();
    let backend=backend(cli.demo)?;
    if cli.demo { eprintln!("DEMO — simulated reader, no Windows biometric changes."); }
    if matches!(&cli.command,Some(Command::Readers)) {
        for unit in backend.units()? { println!("[{}] {} | {} | {} | firmware {}",unit.id,unit.title(),unit.manufacturer,unit.model,unit.firmware); }
        return Ok(());
    }
    let mut labels=Labels::open(cli.demo)?;
    match cli.command {
        #[cfg(windows)]
        Some(Command::Capture{directory,action}) => capture::serve(&directory,action,backend.as_ref(),&labels),
        None if !io::stdin().is_terminal() || !io::stdout().is_terminal() => list(backend.as_ref(), &labels),
        None => tui::run(backend.as_ref(),app::App::new(labels,cli.demo)),
        Some(Command::List)=>list(backend.as_ref(),&labels),
        Some(Command::Readers)=>unreachable!(),
        Some(Command::Test{repeat})=>test(backend.as_ref(),&labels,repeat,false).map(|_| ()),
        Some(Command::Enroll{unit,slot})=>{
            bio::validate_enroll(slot)?;
            let reader=find_unit(backend.as_ref(),unit)?;
            match run_capture(|control|backend.enroll(&reader,slot,control))? {
                Enrollment::Created=>{
                    println!("Enrolled reader {unit}, subtype {slot}.");
                    if let Err(e)=labels.remove(&reader,slot) { eprintln!("Enrollment saved; label cleanup failed: {e:#}"); }
                }
                Enrollment::Existing=>println!("Windows reported an existing template."),
            }
            Ok(())
        }
        Some(Command::Rename{unit,slot,label})=>{
            let reader=find_unit(backend.as_ref(),unit)?;
            ensure!(backend.slots(&reader)?.contains(&slot),"Subtype is not enrolled");
            labels.set(&reader,slot,&label)?;
            println!("Local label saved."); Ok(())
        }
        Some(Command::Delete{unit,slot,yes})=>{
            bio::validate_delete(slot)?;
            let reader=find_unit(backend.as_ref(),unit)?;
            ensure!(backend.slots(&reader)?.contains(&slot),"Subtype is not enrolled");
            if !yes {
                ensure!(io::stdin().is_terminal(),"Deletion requires confirmation. Pass --yes to explicitly confirm.");
                print!("Permanently delete '{}' (reader {unit}, subtype {slot})? Type DELETE: ", labels.name(&reader,slot));
                io::stdout().flush()?;
                let mut answer=String::new(); io::stdin().read_line(&mut answer)?;
                if answer.trim()!="DELETE" { println!("Deletion cancelled."); return Ok(()); }
            }
            backend.delete(&reader,slot)?;
            println!("Deleted reader {unit}, subtype {slot}.");
            if let Err(e)=labels.remove(&reader,slot) { eprintln!("Deletion saved; label cleanup failed: {e:#}"); }
            Ok(())
        }
    }
}

fn main() {
    if let Err(e)=main_result() { eprintln!("lazybio: {e:#}"); std::process::exit(1); }
}
