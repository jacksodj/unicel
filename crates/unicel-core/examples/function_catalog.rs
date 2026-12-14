//! Prints the function catalogue (`docs/FUNCTIONS.md`) from the registry and
//! the Excel baseline.
//!
//! Run from the repository root:
//! `cargo run -p unicel-core --example function_catalog > docs/FUNCTIONS.md`

use unicel_core::formula::functions::catalog;

fn main() {
    print!("{}", catalog::markdown());
}
