//! Prints the function catalogue (`docs/FUNCTIONS.md`) from the registry and
//! the Excel baseline.
//!
//! Run from the repository root:
//! `cargo run --example function_catalog > docs/FUNCTIONS.md`

use unicel_lib::core::formula::functions::catalog;

fn main() {
    print!("{}", catalog::markdown());
}
