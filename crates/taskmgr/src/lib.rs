#![forbid(unsafe_code)]
//! Task Manager foundations: critical OS process protection, fixed-capacity sparkline buffers,
//! and process grouping/sorting/filtering models.

pub mod history;
pub mod intel;
pub mod journal;
pub mod safety;
pub mod tree;

pub use history::RingSeries;
pub use intel::{
    ActionRisk, ProcessInsight, ProcessIntelligenceTracker, StartupInsight, analyze_startup_apps,
};
pub use journal::{
    AlertEntry, AlertJournal, DEFAULT_DEDUPE_COOLDOWN_SECS, DEFAULT_MAX_JOURNAL_BYTES, DEFAULT_MAX_PENDING,
};
pub use safety::{ProcessRisk, SafetyTier, can_terminate, classify_process, inspect_process};
pub use tree::{ProcessGroup, ProcessSort, build_process_groups};
