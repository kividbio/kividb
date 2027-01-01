pub mod canary;
pub mod check;
pub mod crc;
pub mod disk;
pub mod engine;
pub mod model;
pub mod rng;
pub mod store;

/// Deliberately broken variants. Each must make at least one experiment fail.
#[derive(Clone, Copy, Default, Debug)]
pub struct Mutants {
    pub skip_append_sync: bool,
    pub skip_root_data_sync: bool,
    pub skip_root_dir_sync: bool,
    pub ignore_failed_segment: bool,
    pub retry_sync_as_proof: bool,
    pub short_write_installs: bool,
    pub reclaim_ignores_roots: bool,
    pub retire_before_install_sync: bool,
    pub root_failure_drops_prev: bool,
    pub extent_rule_too_permissive: bool,
}

impl Mutants {
    pub const NAMES: &'static [&'static str] = &[
        "skip_append_sync",
        "skip_root_data_sync",
        "skip_root_dir_sync",
        "ignore_failed_segment",
        "retry_sync_as_proof",
        "short_write_installs",
        "reclaim_ignores_roots",
        "retire_before_install_sync",
        "root_failure_drops_prev",
        "extent_rule_too_permissive",
    ];

    pub fn by_name(name: &str) -> Option<Mutants> {
        let mut m = Mutants::default();
        match name {
            "none" => {}
            "skip_append_sync" => m.skip_append_sync = true,
            "skip_root_data_sync" => m.skip_root_data_sync = true,
            "skip_root_dir_sync" => m.skip_root_dir_sync = true,
            "ignore_failed_segment" => m.ignore_failed_segment = true,
            "retry_sync_as_proof" => m.retry_sync_as_proof = true,
            "short_write_installs" => m.short_write_installs = true,
            "reclaim_ignores_roots" => m.reclaim_ignores_roots = true,
            "retire_before_install_sync" => m.retire_before_install_sync = true,
            "root_failure_drops_prev" => m.root_failure_drops_prev = true,
            "extent_rule_too_permissive" => m.extent_rule_too_permissive = true,
            _ => return None,
        }
        Some(m)
    }
}
