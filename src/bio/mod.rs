use anyhow::{bail, Result};
use std::sync::{atomic::{AtomicBool, Ordering}, mpsc::Sender, Arc};

mod demo;
pub use demo::Demo;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::WindowsBio;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unit {
    pub id: u32,
    pub instance: String,
    pub description: String,
    pub manufacturer: String,
    pub model: String,
    pub firmware: String,
}

impl Unit {
    pub fn title(&self) -> String {
        if self.description.is_empty() {
            if self.model.is_empty() { format!("Reader {}", self.id) } else { self.model.clone() }
        } else { self.description.clone() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Identification {
    Matched { unit: u32, slot: u8 },
    NoMatch,
    BadCapture(u32),
    OtherAccount,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub enum Enrollment {
    Created,
    Existing,
}

#[derive(Clone)]
pub struct Control {
    cancel: Arc<AtomicBool>,
    progress: Sender<String>,
}

impl Control {
    pub fn new(progress: Sender<String>) -> Self {
        Self { cancel: Arc::new(AtomicBool::new(false)), progress }
    }
    pub fn cancel(&self) { self.cancel.store(true, Ordering::SeqCst); }
    pub fn cancelled(&self) -> bool { self.cancel.load(Ordering::SeqCst) }
    pub fn check(&self) -> Result<()> {
        if self.cancelled() { bail!("Operation cancelled"); }
        Ok(())
    }
    pub fn report(&self, message: impl Into<String>) {
        let _ = self.progress.send(message.into());
    }
}

pub trait Backend: Send + Sync {
    fn units(&self) -> Result<Vec<Unit>>;
    fn slots(&self, unit: &Unit) -> Result<Vec<u8>>;
    fn identify(&self, control: &Control) -> Result<Identification>;
    fn enroll(&self, unit: &Unit, slot: u8, control: &Control) -> Result<Enrollment>;
    fn delete(&self, unit: &Unit, slot: u8) -> Result<()>;
}

pub const ENROLLABLE: [u8; 10] = [1,2,3,4,5,6,7,8,9,10];

pub fn slot_name(slot: u8) -> &'static str {
    match slot {
        1 => "Right thumb", 2 => "Right index", 3 => "Right middle",
        4 => "Right ring", 5 => "Right little", 6 => "Left thumb",
        7 => "Left index", 8 => "Left middle", 9 => "Left ring",
        10 => "Left little", _ => "Unspecified",
    }
}

pub fn reject_hint(code: u32) -> &'static str {
    match code {
        1 => "too high", 2 => "too low", 3 => "too far left", 4 => "too far right",
        5 => "too fast", 6 => "too slow", 7 => "poor quality", 8 => "skewed",
        9 => "too short", 10 => "merge failure", _ => "unknown reason",
    }
}

pub fn validate_delete(slot: u8) -> Result<()> {
    // Never pass NO_INFORMATION or ANY to WinBioDeleteTemplate.
    if slot == 0 || slot == 255 { bail!("Unsafe or non-addressable subtype: {slot}"); }
    Ok(())
}

pub fn validate_enroll(slot: u8) -> Result<()> {
    if !ENROLLABLE.contains(&slot) { bail!("Enrollment requires a finger slot from 1 to 10"); }
    Ok(())
}

pub fn parse_slot(s: &str) -> std::result::Result<u8, String> {
    let v = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u8::from_str_radix(hex, 16)
    } else { s.parse::<u8>() };
    v.map_err(|_| "Expected a number (0–255) or hexadecimal slot (0x01–0xFF)".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn no_wildcards() { assert!(validate_delete(0).is_err()); assert!(validate_delete(255).is_err()); assert!(validate_delete(2).is_ok()); }
    #[test] fn parses_slots() { assert_eq!(parse_slot("0x0A"), Ok(10)); assert_eq!(parse_slot("2"), Ok(2)); assert!(parse_slot("256").is_err()); }
    #[test] fn enrollment_is_specific() { assert!(validate_enroll(1).is_ok()); assert!(validate_enroll(10).is_ok()); assert!(validate_enroll(13).is_err()); }
}
