//! The updater against a build signed in CI (docs/updater.md).
#![cfg(feature = "updater")]

/// The updater library itself accepts a real signed build: address,
/// installer kind, key and signed version. `GTAFORGE_SIGNED_BUILD` is a
/// folder with the CI's `latest.json` and installer.
#[test]
#[ignore = "needs a signed build via GTAFORGE_SIGNED_BUILD"]
fn a_signed_build_is_accepted() {
    use std::io::{BufRead, BufReader, Write};
    use tauri_plugin_updater::UpdaterExt;

    let dir = std::env::var("GTAFORGE_SIGNED_BUILD").expect("folder");
    let dir = std::path::PathBuf::from(dir);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let text = std::fs::read_to_string(dir.join("latest.json")).expect("latest.json");
    let mut json: serde_json::Value = serde_json::from_str(&text).expect("json");
    let version = json["version"].as_str().expect("version").to_string();
    let url = &mut json["platforms"]["windows-x86_64-nsis"]["url"];
    let name = url
        .as_str()
        .and_then(|u| u.rsplit('/').next())
        .expect("url")
        .to_string();
    let exe = std::fs::read(dir.join(&name)).expect("installer");
    *url = format!("{base}/{name}").into();
    let size = exe.len();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let mut s = s.expect("connection");
            let mut line = String::new();
            let mut r = BufReader::new(s.try_clone().expect("clone"));
            r.read_line(&mut line).expect("request");
            let mut rest = String::new();
            while r.read_line(&mut rest).expect("header") > 2 {
                rest.clear();
            }
            let body = if line.contains("latest.json") {
                json.to_string().into_bytes()
            } else {
                exe.clone()
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            s.write_all(head.as_bytes()).expect("head");
            s.write_all(&body).expect("body");
        }
    });

    let config: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.release.conf.json")).expect("config");
    let mut context = tauri::test::mock_context(tauri::test::noop_assets());
    context
        .config_mut()
        .plugins
        .0
        .insert("updater".into(), config["plugins"]["updater"].clone());
    let app = tauri::test::mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .expect("app");
    let updater = |target: &str| {
        app.updater_builder()
            .endpoints(vec![format!("{base}/latest.json").parse().expect("url")])
            .expect("endpoint")
            .target(target)
            .build()
            .expect("updater")
    };
    tauri::async_runtime::block_on(async {
        let mut update = updater("windows-x86_64-nsis")
            .check()
            .await
            .expect("check")
            .expect("newer than the test app");
        assert_eq!(update.version, version);
        let bytes = update.download(|_, _| {}, || {}).await.expect("signature");
        assert_eq!(bytes.len(), size);
        // The same file under another version number is refused.
        update.version = "99.0.0".into();
        assert!(update.download(|_, _| {}, || {}).await.is_err());
        // An MSI copy is not offered the NSIS installer.
        assert!(updater("windows-x86_64-msi").check().await.is_err());
    });
}
