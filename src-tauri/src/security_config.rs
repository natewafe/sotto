//! Tests that keep the shipped security settings from sliding back: the web
//! page's Content Security Policy, the asset protocol's scope, what each
//! window may call, and the updater's trust settings.

use serde_json::Value;

const BASE_CONF: &str = include_str!("../tauri.conf.json");
const STUDENT_CONF: &str = include_str!("../tauri.student.conf.json");
const DEFAULT_CAP: &str = include_str!("../capabilities/default.json");
const DESKTOP_CAP: &str = include_str!("../capabilities/desktop.json");
const OVERLAY_CAP: &str = include_str!("../capabilities/overlay.json");
const CARGO_TOML: &str = include_str!("../Cargo.toml");

fn json(text: &str) -> Value {
    serde_json::from_str(text).expect("valid JSON")
}

fn directive<'a>(csp: &'a Value, name: &str) -> &'a str {
    csp.get(name)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("CSP has no {name}"))
}

#[test]
fn the_page_has_a_strict_content_security_policy() {
    let conf = json(BASE_CONF);
    let csp = &conf["app"]["security"]["csp"];
    assert!(csp.is_object(), "csp must be set, found {csp}");
    let script = directive(csp, "script-src");
    for bad in [
        "unsafe-inline",
        "unsafe-eval",
        "*",
        "http:",
        "https:",
        "data:",
    ] {
        assert!(!script.contains(bad), "script-src allows {bad}: {script}");
    }
    assert_eq!(directive(csp, "default-src"), "'self'");
    assert_eq!(directive(csp, "object-src"), "'none'");
    assert_eq!(directive(csp, "frame-src"), "'none'");
    // The page talks only to the app (IPC), never to the internet.
    let connect = directive(csp, "connect-src");
    assert!(
        !connect.contains("https:") && !connect.contains('*'),
        "{connect}"
    );
    // The student overlay must not replace these settings.
    assert!(json(STUDENT_CONF)["app"]["security"].is_null());
}

#[test]
fn the_asset_protocol_cannot_read_the_whole_disk() {
    let conf = json(BASE_CONF);
    let asset = &conf["app"]["security"]["assetProtocol"];
    // Only the recordings folder is allowed, at runtime (managers/history.rs).
    assert_eq!(asset["scope"], serde_json::json!([]), "scope: {asset}");
}

fn permissions(cap: &Value) -> Vec<String> {
    cap["permissions"]
        .as_array()
        .expect("permissions")
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

#[test]
fn each_window_gets_only_what_it_needs() {
    let default = json(DEFAULT_CAP);
    let desktop = json(DESKTOP_CAP);
    let overlay = json(OVERLAY_CAP);
    assert_eq!(default["windows"], serde_json::json!(["main"]));
    assert_eq!(desktop["windows"], serde_json::json!(["main"]));
    assert_eq!(overlay["windows"], serde_json::json!(["recording_overlay"]));
    assert_eq!(permissions(&overlay), vec!["core:default"]);

    for cap in [&default, &desktop, &overlay] {
        for p in permissions(cap) {
            for banned in [
                "shell:",
                "fs:write",
                "fs:allow-write",
                "fs:allow-remove",
                "fs:allow-rename",
                "fs:default",
                "http:",
                "opener:allow-open-path",
                "core:webview:allow-create",
                // Used only from Rust; the page has no business with them
                // (the store plugin writes JSON to whatever path it is given).
                "store:",
                "autostart:",
                "global-shortcut:",
                "clipboard-manager:",
                "sql:",
            ] {
                assert!(!p.starts_with(banned), "{p} is too broad");
            }
        }
    }
    // The file-system scope covers the recordings folder only.
    let fs_scope = default["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["identifier"] == "fs:scope")
        .expect("fs:scope");
    for entry in fs_scope["allow"].as_array().unwrap() {
        let path = entry["path"].as_str().unwrap();
        assert!(path.starts_with("$APPDATA/recordings"), "fs scope {path}");
    }
}

#[test]
fn release_builds_have_no_devtools() {
    let tauri_line = CARGO_TOML
        .lines()
        .skip_while(|l| !l.starts_with("tauri = {"))
        .take_while(|l| !l.trim_start().starts_with("] }"))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!tauri_line.contains("devtools"), "{tauri_line}");
}

/// The updater may only install files signed with Sotto's key, fetched over
/// HTTPS from Sotto's own GitHub releases.
#[test]
fn the_updater_only_trusts_signed_releases_from_github() {
    for text in [BASE_CONF, STUDENT_CONF] {
        assert!(!text.contains("dangerousInsecureTransportProtocol"));
        assert!(!text.contains("dangerousAcceptInvalidCerts"));
        let conf = json(text);
        let updater = &conf["plugins"]["updater"];
        let endpoints = updater["endpoints"].as_array().cloned().unwrap_or_default();
        if endpoints.is_empty() {
            continue;
        }
        let pubkey = updater["pubkey"].as_str().unwrap_or_default();
        assert!(pubkey.len() > 40, "endpoints without a signing key");
        for e in endpoints {
            let url = e.as_str().unwrap();
            assert!(
                url.starts_with("https://github.com/natewafe/sotto/"),
                "update endpoint {url}"
            );
        }
    }
}
