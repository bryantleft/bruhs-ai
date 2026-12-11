//! Permission and offline-model callbacks may arrive after cancellation.
#[derive(Default)]
pub struct RecordingGate {
    generation: u64,
    mounted: bool,
    foreground: bool,
    starting: bool,
}
impl RecordingGate {
    pub fn mounted(&self) -> bool {
        self.mounted
    }
    pub fn starting(&self) -> bool {
        self.starting
    }
    pub fn mount(&mut self, foreground: bool) {
        self.cancel();
        self.mounted = true;
        self.foreground = foreground;
    }
    pub fn unmount(&mut self) {
        self.cancel();
        self.mounted = false;
    }
    pub fn set_foreground(&mut self, foreground: bool) {
        self.foreground = foreground;
        if !foreground {
            self.cancel()
        }
    }
    pub fn cancel(&mut self) {
        self.generation += 1;
        self.starting = false;
    }
    pub fn begin(&mut self) -> Option<u64> {
        if !self.mounted || !self.foreground || self.starting {
            return None;
        }
        self.generation += 1;
        self.starting = true;
        Some(self.generation)
    }
    pub fn current(&self, id: u64) -> bool {
        self.mounted && self.foreground && self.generation == id
    }
    pub fn finish(&mut self, id: u64) -> bool {
        if !self.current(id) {
            return false;
        }
        self.starting = false;
        true
    }
}
