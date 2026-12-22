use std::path::PathBuf;

fn main() {
    // Workaround: tauri-winres escapes `'` as `\'` when writing resource.rc, which
    // RC.EXE cannot read. If the checkout path contains an apostrophe, copy the icon
    // into OUT_DIR and point the resource compiler there. OUT_DIR itself must then be
    // apostrophe-free, i.e. set CARGO_TARGET_DIR outside the checkout
    // (see docs/dev-setup.md).
    let manifest_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let mut attrs = tauri_build::Attributes::new();
    if manifest_dir.to_string_lossy().contains('\'') {
        let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default());
        if out_dir.to_string_lossy().contains('\'') {
            println!(
                "cargo:warning=Checkout path contains an apostrophe; set CARGO_TARGET_DIR to a \
                 folder without one (see docs/dev-setup.md) or the resource compiler will fail."
            );
        }
        let icon = out_dir.join("icon.ico");
        if std::fs::copy(manifest_dir.join("icons").join("icon.ico"), &icon).is_ok() {
            attrs = attrs
                .windows_attributes(tauri_build::WindowsAttributes::new().window_icon_path(icon));
        }
    }
    // A test that starts a Tauri app (tests/signed_update.rs) needs the same
    // Common Controls 6 manifest as the app, or Windows does not load it.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
        && std::env::var_os("CARGO_FEATURE_UPDATER").is_some()
    {
        println!("cargo:rustc-link-arg-tests=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-tests=/MANIFESTDEPENDENCY:type='win32' \
             name='Microsoft.Windows.Common-Controls' version='6.0.0.0' \
             processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'"
        );
    }
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::try_build(attrs).expect("tauri build script failed");
}
