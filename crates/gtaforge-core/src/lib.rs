//! GTAForge core library.
//!
//! Plain Rust with no Tauri dependency, so everything here can be unit- and
//! integration-tested without a window or a real game install.
//!
//! Modules (more are added each milestone):
//! - [`mask`]    — masks personal paths in logs and bug reports
//! - [`logging`] — `tracing` setup with rolling log files
//! - [`paths`]   — layout of GTAForge's own AppData directory
//!
//! RPF archive access lives in the separate `gtaforge-rpf` crate (re-exported
//! as [`rpf`]).

pub mod answers;
pub mod backup_cleanup;
pub mod backup_location;
pub mod compat;
pub mod compat_patch;
pub mod conflicts;
pub mod db;
pub mod deps;
pub mod disk_usage;
pub mod doctor;
pub mod dotnet_patch;
pub mod engine;
pub mod game;
pub mod game_settings;
pub mod gameconfig;
pub mod gameconfig_check;
pub mod gfpack;
pub mod handlers;
pub mod hash;
pub mod intake;
pub mod journal;
pub mod kept_settings;
pub mod launch_check;
pub mod limits;
pub mod lml;
pub mod logging;
pub mod map_names;
pub mod mask;
pub mod member_patch;
pub mod mod_facts;
pub mod mod_install;
pub mod modtree;
pub mod multipart;
pub mod oiv;
pub mod oiv_files;
pub mod pack_list;
pub mod paths;
pub mod pe_facts;
pub mod policy;
pub mod presentation;
pub mod replace_install;
pub mod reshade;
pub mod script_check;
pub mod script_needs;
pub mod support_report;
pub mod tool_family;
pub mod vanilla;
pub mod vehicle_pack;
pub mod vehicle_rename;
pub mod vehicle_sound;
pub mod xmldom;

pub use gtaforge_rpf as rpf;

/// Version of the core crate, shown in the About screen.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");
