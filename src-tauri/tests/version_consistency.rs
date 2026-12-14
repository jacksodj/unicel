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

/// The iOS app's marketing and build versions (`Info.plist`, and the
/// `project.yml` it is generated from) are the app's version too.
#[test]
fn the_ios_project_carries_the_version() {
    let apple = Path::new(env!("CARGO_MANIFEST_DIR")).join("gen/apple");
    let cargo = env!("CARGO_PKG_VERSION");

    let plist = std::fs::read_to_string(apple.join("unicel_iOS/Info.plist")).unwrap();
    for key in ["CFBundleShortVersionString", "CFBundleVersion"] {
        let after = plist
            .split(&format!("<key>{key}</key>"))
            .nth(1)
            .unwrap_or_else(|| panic!("Info.plist has no {key}"));
        let value = after
            .split("<string>")
            .nth(1)
            .and_then(|rest| rest.split("</string>").next())
            .unwrap_or_else(|| panic!("Info.plist {key} is not a string"));
        assert_eq!(
            value, cargo,
            "Info.plist {key} disagrees with the workspace"
        );
    }

    let project = std::fs::read_to_string(apple.join("project.yml")).unwrap();
    for key in ["CFBundleShortVersionString", "CFBundleVersion"] {
        let line = project
            .lines()
            .find(|line| line.trim_start().starts_with(&format!("{key}:")))
            .unwrap_or_else(|| panic!("project.yml has no {key}"));
        let value = line.split(':').nth(1).unwrap().trim().trim_matches('"');
        assert_eq!(
            value, cargo,
            "project.yml {key} disagrees with the workspace"
        );
    }
}

/// The Xcode project bundles the example workbooks from `gen/apple/assets`,
/// where the Tauri CLI copies the app's resources; the copies checked in
/// there must be the bundled ones.
#[test]
fn the_ios_examples_are_the_bundled_ones() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ios = manifest_dir.join("gen/apple/assets/examples");
    for (name, _) in unicel_lib::commands::example_workbooks() {
        let shipped = std::fs::read(manifest_dir.join("examples").join(&name)).unwrap();
        let copy = std::fs::read(ios.join(&name))
            .unwrap_or_else(|e| panic!("gen/apple/assets/examples/{name} is missing: {e}"));
        assert!(
            shipped == copy,
            "gen/apple/assets/examples/{name} differs from src-tauri/examples/{name}"
        );
    }
}
