use crate::bio::Control;
use anyhow::{anyhow, Result};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use std::{sync::mpsc, thread, time::Duration};

pub fn cancel_key(key: crossterm::event::KeyEvent) -> bool {
    key.kind != KeyEventKind::Release &&
        (key.code == KeyCode::Esc || (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c')))
}

// UI remains responsive while the native synchronous WinBio operation runs.
pub fn run<T, F, R>(job: F, mut render: R) -> Result<T>
where T: Send, F: FnOnce(&Control) -> Result<T> + Send, R: FnMut(&str) -> Result<()> {
    run_with_cancel(job, &mut render).map(|(value, _)| value)
}

// A completed capture can race with Esc. Preserve the result and stop any repeat loop.
pub fn run_with_cancel<T, F, R>(job: F, mut render: R) -> Result<(T, bool)>
where T: Send, F: FnOnce(&Control) -> Result<T> + Send, R: FnMut(&str) -> Result<()> {
    let (progress_tx, progress_rx) = mpsc::channel();
    let control = Control::new(progress_tx);
    let cloned = control.clone();
    let (result_tx, result_rx) = mpsc::sync_channel(1);
    thread::scope(|scope| {
        scope.spawn(move || { let _ = result_tx.send(job(&cloned)); });
        let result = (|| {
            let mut message = "Preparing biometric session...".to_string();
            loop {
                while let Ok(progress) = progress_rx.try_recv() { message = progress; }
                match result_rx.try_recv() {
                    Ok(value) => return value.map(|outcome| (outcome, control.cancelled())),
                    Err(mpsc::TryRecvError::Disconnected) => return Err(anyhow!("Biometric worker stopped")),
                    Err(mpsc::TryRecvError::Empty) => (),
                }
                render(&message)?;
                if event::poll(Duration::from_millis(100))? {
                    if let Event::Key(key) = event::read()? {
                        if cancel_key(key) {
                            control.cancel();
                            message = "Cancellation requested; waiting for Windows...".into();
                        }
                    }
                }
            }
        })();
        // On rendering/input failure, ask the driver to stop before joining the worker.
        if result.is_err() { control.cancel(); }
        result
    })
}
