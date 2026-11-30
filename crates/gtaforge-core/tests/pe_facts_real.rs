//! M3 3.1 against real script files (not in the repo). The expected values
//! were read with .NET's own metadata reader (reflection-only, nothing run)
//! and recorded in `docs/manual-tests/M3-materials.md`.
//!
//! `GTAFORGE_PE_SAMPLES=<folder with the unpacked M3 archives> cargo test -p gtaforge-core --test pe_facts_real -- --ignored --nocapture`

use std::path::{Path, PathBuf};

use gtaforge_core::pe_facts::read;

fn find(root: &Path, name: &str) -> PathBuf {
    fn walk(dir: &Path, name: &str) -> Option<PathBuf> {
        for e in std::fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(f) = walk(&p, name) {
                    return Some(f);
                }
            } else if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) {
                return Some(p);
            }
        }
        None
    }
    walk(root, name).unwrap_or_else(|| panic!("{name} not found"))
}

#[test]
#[ignore = "needs the real M3 archives via GTAFORGE_PE_SAMPLES"]
fn real_scripts_match_the_reference_values() {
    let root = PathBuf::from(std::env::var("GTAFORGE_PE_SAMPLES").expect("GTAFORGE_PE_SAMPLES"));
    let ver = |file: &str, asm: &str| {
        read(&find(&root, file))
            .expect(file)
            .reference(asm)
            .map(|r| r.version_string())
    };
    assert_eq!(
        ver("SimplePoliceMenu.dll", "ScriptHookVDotNet3").as_deref(),
        Some("3.6.0.0")
    );
    assert_eq!(
        ver("SimplePoliceMenu.dll", "LemonUI.SHVDN3").as_deref(),
        Some("2.2.0.0")
    );
    assert_eq!(
        ver("MPMenu_Legacy.dll", "ScriptHookVDotNet3").as_deref(),
        Some("3.7.0.166")
    );
    assert_eq!(
        ver("MPMenu_Enhanced.dll", "ScriptHookVDotNet3").as_deref(),
        Some("3.9.0.0")
    );
    assert_eq!(
        ver("LemonUI.SHVDN3.dll", "ScriptHookVDotNet3").as_deref(),
        Some("3.6.0.0")
    );
    let lemon = read(&find(&root, "LemonUI.SHVDN3.dll")).expect("lemon");
    let own = lemon.dotnet.and_then(|d| d.assembly).expect("own");
    assert_eq!(
        (own.name.as_str(), own.version_string().as_str()),
        ("LemonUI.SHVDN3", "2.2.0.0")
    );
    let trainer = read(&find(&root, "TrainerV.asi")).expect("trainer");
    assert!(trainer.pe64 && trainer.dotnet.is_none());
    assert!(
        trainer.imports_dll("ScriptHookV.dll"),
        "{:?}",
        trainer.imports
    );
    println!("TrainerV.asi imports: {:?}", trainer.imports);
}
