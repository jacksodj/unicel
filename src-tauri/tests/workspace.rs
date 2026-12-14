//! Rules about the workspace as a whole (decision D58,
//! `docs/ARCHITECTURE.md`):
//!
//! - dependencies point one way: the shell depends on `unicel-app`, which
//!   depends on `unicel-core`; `unicel-mcp` depends on `unicel-core`; the
//!   engine depends on no other Unicel crate and nothing depends on Tauri
//!   except the shell;
//! - every crate is formatted with rustfmt (CI's `cargo fmt
//!   --manifest-path=./src-tauri/Cargo.toml --check` checks only this
//!   crate, so this test covers the others).
//!
//! Both read the workspace through `cargo` itself (`cargo metadata`,
//! `cargo fmt`), so they see exactly what a build sees.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

const SHELL: &str = "unicel";
const CORE: &str = "unicel-core";
const APP: &str = "unicel-app";
const MCP: &str = "unicel-mcp";

fn cargo() -> Command {
    Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string()))
}

fn manifest() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("Cargo.toml")
        .to_string_lossy()
        .into_owned()
}

/// Each workspace package's dependencies, by kind: `normal`, `build` or
/// `dev`.
fn dependencies() -> BTreeMap<String, BTreeMap<&'static str, Vec<String>>> {
    let output = cargo()
        .args([
            "metadata",
            "--format-version",
            "1",
            "--no-deps",
            "--offline",
        ])
        .args(["--manifest-path", &manifest()])
        .output()
        .expect("cargo metadata runs");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut packages = BTreeMap::new();
    for package in metadata["packages"].as_array().unwrap() {
        let mut by_kind: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
        for dependency in package["dependencies"].as_array().unwrap() {
            let kind = match dependency["kind"].as_str() {
                None => "normal",
                Some("build") => "build",
                Some(_) => "dev",
            };
            let name = dependency["name"].as_str().unwrap().to_string();
            by_kind.entry(kind).or_default().push(name);
        }
        packages.insert(package["name"].as_str().unwrap().to_string(), by_kind);
    }
    packages
}

/// The `kinds` dependencies of `package` that `forbidden` matches.
fn offending(
    packages: &BTreeMap<String, BTreeMap<&'static str, Vec<String>>>,
    package: &str,
    kinds: &[&str],
    forbidden: impl Fn(&str) -> bool,
) -> Vec<String> {
    let dependencies = packages
        .get(package)
        .unwrap_or_else(|| panic!("{package} is not in the workspace"));
    kinds
        .iter()
        .flat_map(|kind| dependencies.get(kind).into_iter().flatten())
        .filter(|name| forbidden(name))
        .cloned()
        .collect()
}

fn is_tauri(name: &str) -> bool {
    name == "tauri" || name.starts_with("tauri-")
}

fn is_unicel(name: &str) -> bool {
    name == SHELL || name.starts_with("unicel-")
}

#[test]
fn the_engine_depends_on_no_other_unicel_crate_and_not_on_tauri() {
    let packages = dependencies();
    // Not even for its tests: a dev-dependency on a crate that depends on
    // the engine would build a second copy of the engine's types.
    let found = offending(&packages, CORE, &["normal", "build", "dev"], |name| {
        is_tauri(name) || is_unicel(name)
    });
    assert!(found.is_empty(), "{CORE} must not depend on {found:?}");
}

#[test]
fn the_application_layer_depends_on_the_engine_only() {
    let packages = dependencies();
    let found = offending(&packages, APP, &["normal", "build"], |name| {
        is_tauri(name) || (is_unicel(name) && name != CORE)
    });
    assert!(found.is_empty(), "{APP} must not depend on {found:?}");
    // Its tests may use the MCP server (to check the grid and MCP agree),
    // never Tauri or the shell.
    let found = offending(&packages, APP, &["dev"], |name| {
        is_tauri(name) || name == SHELL
    });
    assert!(
        found.is_empty(),
        "{APP}'s tests must not depend on {found:?}"
    );
}

#[test]
fn the_mcp_server_depends_on_the_engine_only() {
    let packages = dependencies();
    let found = offending(&packages, MCP, &["normal", "build", "dev"], |name| {
        is_tauri(name) || (is_unicel(name) && name != CORE)
    });
    assert!(found.is_empty(), "{MCP} must not depend on {found:?}");
}

#[test]
fn the_shell_reaches_the_engine_only_through_the_application_layer() {
    let packages = dependencies();
    let found = offending(&packages, SHELL, &["normal", "build", "dev"], |name| {
        is_unicel(name) && name != APP
    });
    assert!(
        found.is_empty(),
        "{SHELL} must not depend on {found:?}; use unicel-app's re-exports"
    );
}

#[test]
fn every_crate_is_formatted() {
    let available = cargo()
        .args(["fmt", "--version"])
        .output()
        .is_ok_and(|output| output.status.success());
    if !available {
        eprintln!("NOTICE: rustfmt is not installed; skipping the formatting check");
        return;
    }
    let output = cargo()
        .args(["fmt", "--all", "--check", "--manifest-path", &manifest()])
        .output()
        .expect("cargo fmt runs");
    assert!(
        output.status.success(),
        "run `cargo fmt --all` in src-tauri/:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
}
