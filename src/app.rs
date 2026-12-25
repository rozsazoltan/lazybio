use crate::{bio::{Backend, Unit}, labels::Labels};

pub struct Reader {
    pub unit: Unit,
    pub slots: Result<Vec<u8>, String>,
}

pub struct App {
    pub readers: Vec<Reader>,
    pub selected_reader: usize,
    pub selected_slot: usize,
    pub reader_focus: bool,
    pub labels: Labels,
    pub status: String,
    pub demo: bool,
}

impl App {
    pub fn new(labels: Labels, demo: bool) -> Self {
        Self { readers: vec![], selected_reader: 0, selected_slot: 0, reader_focus: false,
            labels, status: String::new(), demo }
    }

    pub fn reader(&self) -> Option<&Reader> { self.readers.get(self.selected_reader) }
    pub fn target(&self) -> Option<(Unit, u8)> {
        let reader = self.reader()?;
        let slot = *reader.slots.as_ref().ok()?.get(self.selected_slot)?;
        Some((reader.unit.clone(), slot))
    }

    pub fn refresh(&mut self, backend: &dyn Backend) {
        let former = self.reader().map(|r| r.unit.id);
        let former_slot = self.target().map(|(_, slot)| slot);
        match backend.units() {
            Err(error) => {
                self.readers.clear(); self.selected_reader = 0; self.selected_slot = 0;
                self.status = format!("Cannot list readers: {error:#}");
            }
            Ok(units) => {
                self.readers = units.into_iter().map(|unit| {
                    let slots = backend.slots(&unit).map_err(|e| format!("{e:#}"));
                    Reader { unit, slots }
                }).collect();
                self.selected_reader = former.and_then(|id| self.readers.iter().position(|r| r.unit.id == id)).unwrap_or(0);
                self.selected_slot = former_slot.and_then(|s| self.reader()?.slots.as_ref().ok()?.iter().position(|&slot| slot == s)).unwrap_or(0);
                self.status = if self.readers.is_empty() {
                    "No system-pool fingerprint readers found. Check driver and ESS compatibility.".into()
                } else if self.readers.iter().any(|r| r.slots.is_err()) {
                    "Some readers could not be enumerated. Select a reader for details.".into()
                } else { format!("{} reader(s) discovered", self.readers.len()) };
            }
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.reader_focus {
            self.selected_reader = shift(self.selected_reader, self.readers.len(), delta);
            self.selected_slot = 0;
        } else {
            let count = self.reader().and_then(|r| r.slots.as_ref().ok()).map_or(0, Vec::len);
            self.selected_slot = shift(self.selected_slot, count, delta);
        }
    }

    pub fn select_match(&mut self, unit: u32, slot: u8) {
        if let Some(i) = self.readers.iter().position(|r| r.unit.id == unit) {
            self.selected_reader = i;
            self.selected_slot = self.reader().and_then(|r| r.slots.as_ref().ok())
                .and_then(|slots| slots.iter().position(|&s| s == slot)).unwrap_or(0);
            self.reader_focus = false;
        }
    }
}

fn shift(index: usize, count: usize, delta: isize) -> usize {
    if count == 0 { 0 } else { index.saturating_add_signed(delta).min(count - 1) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bio::Demo;
    #[test] fn matches_select_reader_and_slot() {
        let demo = Demo::new(); let mut app = App::new(Labels::open(true).unwrap(),true);
        app.refresh(&demo); app.select_match(1,8);
        assert_eq!(app.target().unwrap().1,8);
        app.move_selection(1);
        assert_eq!(app.target().unwrap().1,8);
    }
}
