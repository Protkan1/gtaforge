//! Manual smoke test against the real machine (registry, launchers, game
//! folder). Ignored by default; run with
//! `cargo test -p gtaforge-core --test real_system -- --ignored --nocapture`.

use gtaforge_core::deps::{InstalledMap, Manifest, statuses};
use gtaforge_core::doctor::{DoctorInput, SystemProbes, run};
use gtaforge_core::game::{DiscoveryEnv, PeVersionReader, RealGameFs, SystemRegistry, discover};
use gtaforge_core::mask::PathMasker;

#[test]
#[ignore = "touches the real system; run manually"]
fn print_real_discovery_and_doctor() {
    let masker = PathMasker::from_env();
    let env = DiscoveryEnv {
        registry: &SystemRegistry,
        versions: &PeVersionReader,
        program_data: std::env::var_os("ProgramData").map(Into::into),
    };
    let found = discover(&env);
    println!("found {} install(s)", found.len());
    let manifest = Manifest::embedded().expect("manifest");
    for g in &found {
        println!(
            "- {} | {:?} | build {:?} | {:?}",
            masker.mask(&g.root.display().to_string()),
            g.edition,
            g.build,
            g.sources
        );
        let fs = RealGameFs::new(&g.root);
        let deps = statuses(
            &manifest,
            &fs,
            &PeVersionReader,
            g.build,
            &InstalledMap::new(),
        );
        for d in &deps {
            println!(
                "    dep {:<24} {:?} {:?} {:?}",
                d.id, d.state, d.installed_version, d.reasons
            );
        }
        for c in run(
            &DoctorInput {
                game: g,
                fs: &fs,
                deps: &deps,
                build_change: None,
                orphans: &[],
                limits: None,
                gameconfig: None,
                limits_managed: false,
                gameconfig_source: false,
                risky_mods: 0,
                disabled_mods: (0, 0),
                data_files: &[],
                reshade_auto: false,
            },
            &SystemProbes,
            &SystemProbes,
        ) {
            println!(
                "    check {:<14} {:<12} {:?} {:?}",
                c.id, c.code, c.severity, c.params
            );
        }
    }
}
