pub mod capabilities;
pub mod config;
pub mod ddc;
pub mod error;
pub mod model;
pub mod wol;

pub use capabilities::ParsedCapabilities;
pub use config::{AppConfig, ResolvedDirectHotkey};
pub use ddc::{default_backend, DdcBackend, DdcController};
pub use error::{DiagnosticError, PortShiftError, Result};
pub use model::{DisplayInfo, InputPort, ProbeReport, SwitchResult, VcpValue};
