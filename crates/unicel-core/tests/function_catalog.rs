//! Keeps `docs/FUNCTIONS.md` in step with the function registry.

use unicel_core::formula::functions::catalog;

#[test]
fn docs_functions_md_matches_the_registry() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/FUNCTIONS.md");
    let on_disk = std::fs::read_to_string(path).expect("docs/FUNCTIONS.md exists");
    assert!(
        on_disk == catalog::markdown(),
        "docs/FUNCTIONS.md is out of date. Regenerate it with:\n  \
         cargo run -p unicel-core --example function_catalog > docs/FUNCTIONS.md"
    );
}
