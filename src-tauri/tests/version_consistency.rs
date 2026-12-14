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
    for (name, _) in unicel_app::example_workbooks() {
        let shipped = std::fs::read(manifest_dir.join("examples").join(&name)).unwrap();
        let copy = std::fs::read(ios.join(&name))
            .unwrap_or_else(|e| panic!("gen/apple/assets/examples/{name} is missing: {e}"));
        assert!(
            shipped == copy,
            "gen/apple/assets/examples/{name} differs from src-tauri/examples/{name}"
        );
    }
}

/// The version of each package named `name` in `Cargo.lock` (a lockfile
/// can hold more than one version of a crate).
fn cargo_lock_versions(lock: &str, name: &str) -> Vec<String> {
    lock.split("[[package]]")
        .filter(|entry| {
            entry
                .lines()
                .any(|line| line.trim() == format!("name = \"{name}\""))
        })
        .filter_map(|entry| {
            entry
                .lines()
                .find_map(|line| line.trim().strip_prefix("version = \""))
                .map(|rest| rest.trim_end_matches('"').to_string())
        })
        .collect()
}

/// `major.minor` of a version string.
fn minor_of(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// The Tauri CLI refuses to build when a Tauri crate and its npm package
/// differ in minor version ("Found version mismatched Tauri packages"); the
/// first v0.6.0 release run failed on exactly that (tauri 2.8 against
/// @tauri-apps/api 2.13). This checks the two lockfiles, so the mismatch
/// fails `cargo test` in CI before a release build is started.
#[test]
fn tauri_crates_and_npm_packages_share_their_minor_versions() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo_lock = std::fs::read_to_string(manifest_dir.join("Cargo.lock")).unwrap();
    let npm_lock_path = manifest_dir.join("../package-lock.json");
    let npm_lock: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&npm_lock_path).unwrap()).unwrap();

    // (crate, npm package). The CLI is paired with the tauri crate too:
    // they are released together, one minor version at a time.
    let pairs = [
        ("tauri", "@tauri-apps/api"),
        ("tauri", "@tauri-apps/cli"),
        ("tauri-plugin-dialog", "@tauri-apps/plugin-dialog"),
        ("tauri-plugin-opener", "@tauri-apps/plugin-opener"),
    ];
    for (crate_name, npm_name) in pairs {
        let npm_version = npm_lock["packages"][format!("node_modules/{npm_name}")]["version"]
            .as_str()
            .unwrap_or_else(|| panic!("package-lock.json has no {npm_name}"))
            .to_string();
        let crate_versions = cargo_lock_versions(&cargo_lock, crate_name);
        assert!(!crate_versions.is_empty(), "Cargo.lock has no {crate_name}");
        for crate_version in crate_versions {
            assert_eq!(
                minor_of(&crate_version),
                minor_of(&npm_version),
                "{crate_name} {crate_version} (Cargo.lock) and {npm_name} {npm_version} \
                 (package-lock.json) differ in minor version; the Tauri CLI refuses to build. \
                 Move both to the same minor (src-tauri/Cargo.toml [workspace.dependencies] \
                 and package.json)."
            );
        }
    }
}

#[test]
fn cargo_lock_versions_reads_every_entry_of_a_crate() {
    let lock = "[[package]]\nname = \"tauri\"\nversion = \"2.8.5\"\n\n\
                [[package]]\nname = \"tauri-build\"\nversion = \"2.4.1\"\n\n\
                [[package]]\nname = \"tauri\"\nversion = \"1.6.0\"\n";
    assert_eq!(cargo_lock_versions(lock, "tauri"), ["2.8.5", "1.6.0"]);
    assert_eq!(cargo_lock_versions(lock, "tauri-build"), ["2.4.1"]);
    assert_eq!(minor_of("2.13.0"), "2.13");
}
