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

/// The app bundles the workbooks in `src-tauri/examples`; the copies in the
/// repository's top-level `examples` folder (which the documentation points
/// to) must be the same files.
#[test]
fn the_top_level_examples_are_the_bundled_ones() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let bundled = manifest_dir.join("examples");
    let top_level = manifest_dir.join("../examples");
    let mut names: Vec<String> = std::fs::read_dir(&bundled)
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".usheet"))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    for name in names {
        let shipped = std::fs::read(bundled.join(&name)).unwrap();
        let copy = std::fs::read(top_level.join(&name))
            .unwrap_or_else(|e| panic!("examples/{name} is missing: {e}"));
        assert!(
            shipped == copy,
            "examples/{name} differs from src-tauri/examples/{name}"
        );
    }
}
