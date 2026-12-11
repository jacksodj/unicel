//! The app has one version. It is written in three files (the Cargo
//! workspace, `package.json` and `tauri.conf.json`); they must agree, or
//! the version saved in `.usheet` files and reported by the MCP server
//! differs from the one the app shows.

use std::path::Path;

fn version_in_json(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let json: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    json["version"]
        .as_str()
        .unwrap_or_else(|| panic!("{} has no version", path.display()))
        .to_string()
}

#[test]
fn cargo_package_json_and_tauri_conf_agree_on_the_version() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo = env!("CARGO_PKG_VERSION");
    assert_eq!(
        version_in_json(&manifest_dir.join("tauri.conf.json")),
        cargo,
        "tauri.conf.json and the Cargo workspace disagree"
    );
    assert_eq!(
        version_in_json(&manifest_dir.join("../package.json")),
        cargo,
        "package.json and the Cargo workspace disagree"
    );
}
