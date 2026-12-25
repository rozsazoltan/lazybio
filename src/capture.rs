use crate::{bio, find_unit, run_capture, test, Backend, Labels};
use anyhow::{anyhow, Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::{env, fs::File, path::Path, process::Command};

#[derive(clap::Subcommand)]
pub enum Action {
    Identify {
        #[arg(long)]
        repeat: bool,
    },
    Enroll { unit: u32, slot: u8 },
}

// Conhost does not forward the client exit code. Return only the outcome, never
// a fingerprint, account identity or label. The parent owns the temporary directory.
pub fn run<T: DeserializeOwned>(args: &[&str]) -> Result<T> {
    let directory = tempfile::tempdir()?;
    let root = env::var_os("SystemRoot").context("Missing Windows system root")?;
    let status = Command::new(Path::new(&root).join("System32/conhost.exe"))
        .arg(env::current_exe()?)
        .arg("capture")
        .arg(directory.path())
        .args(args)
        .status()
        .context("Cannot open the fingerprint console")?;
    let file = File::open(directory.path().join("result.json"))
        .with_context(|| format!("Fingerprint console closed without a result ({status})"))?;
    anyhow::ensure!(file.metadata()?.len() > 0, "Fingerprint console closed before completion.");
    let result: Result<T, String> = serde_json::from_reader(file)?;
    result.map_err(|message| anyhow!(message))
}

pub fn serve(directory: &Path, action: Action, backend: &dyn Backend, labels: &Labels) -> Result<()> {
    let file = File::create_new(directory.join("result.json"))?;
    fn send(file: File, result: Result<impl Serialize>) -> Result<()> {
        serde_json::to_writer(file, &result.map_err(|error| format!("{error:#}")))?;
        Ok(())
    }
    match action {
        Action::Identify { repeat } => send(file, test(backend, labels, repeat, true)),
        Action::Enroll { unit, slot } => {
            let result = (|| {
                bio::validate_enroll(slot)?;
                let reader = find_unit(backend, unit)?;
                run_capture(|control| backend.enroll(&reader, slot, control))
            })();
            send(file, result)
        }
    }
}
