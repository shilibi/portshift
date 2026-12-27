use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use portshift_core::{AppConfig, DdcController, ProbeReport};

pub struct AppState {
    pub controller: DdcController,
    pub config: Mutex<AppConfig>,
    pub last_probe: Mutex<Option<ProbeReport>>,
    pub hud_generation: AtomicU64,
}

impl AppState {
    pub fn new() -> Self {
        let config = AppConfig::load_default().unwrap_or_default();
        let controller = DdcController::system();
        Self {
            controller,
            config: Mutex::new(config),
            last_probe: Mutex::new(None),
            hud_generation: AtomicU64::new(0),
        }
    }

    pub fn next_hud_generation(&self) -> u64 {
        self.hud_generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn current_hud_generation(&self) -> u64 {
        self.hud_generation.load(Ordering::SeqCst)
    }
}
