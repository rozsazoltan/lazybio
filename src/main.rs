mod app;
mod bio;
mod labels;
mod tui;
mod worker;

use anyhow::{anyhow, ensure, Result};
use bio::{Backend, Enrollment, Identification, Unit};
use clap::{Parser, Subcommand};
use labels::Labels;
use std::io::{self, IsTerminal, Write};

#[derive(Parser)]
#[command(name = "lazybio", version, about = "Keyboard-first Windows fingerprint manager")]
struct Cli {
    /// Use a virtual reader. Never accesses hardware or writes real labels.
    #[arg(long, global = true)]
    demo: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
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
    let mut last=String::new();
    let _raw=RawMode::new()?;
    worker::run(job,|message| {
        if message != last {
            print!("{message}\r\n"); io::stdout().flush()?; last=message.to_string();
        }
        Ok(())
    })
}

fn test(backend:&dyn Backend,labels:&Labels,repeat:bool)->Result<()> {
    loop {
        match run_capture(|control| backend.identify(control)) {
            Ok(Identification::Matched{unit,slot}) => {
                let name=find_unit(backend,unit).ok().map(|u| labels.name(&u,slot)).unwrap_or_else(||format!("Slot {slot}"));
                println!("MATCH: {name} | reader {unit} | subtype {slot} (0x{slot:02X})");
            }
            Ok(Identification::NoMatch) => println!("NO MATCH"),
            Ok(Identification::BadCapture(code))=>println!("BAD CAPTURE: {} ({code})",bio::reject_hint(code)),
            Ok(Identification::OtherAccount)=>println!("MATCH: not this Windows account"),
            Err(e) => {
                if format!("{e:#}").contains("Operation cancelled") { println!("Cancelled."); return Ok(()); }
                return Err(e);
            }
        }
        if !repeat { return Ok(()); }
        println!("Lift your finger, then touch again. Esc cancels.");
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
        None if !io::stdin().is_terminal() || !io::stdout().is_terminal() => list(backend.as_ref(), &labels),
        None => tui::run(backend.as_ref(),app::App::new(labels,cli.demo)),
        Some(Command::List)=>list(backend.as_ref(),&labels),
        Some(Command::Readers)=>unreachable!(),
        Some(Command::Test{repeat})=>test(backend.as_ref(),&labels,repeat),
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
