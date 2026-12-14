//! Write the self-checking Excel exports: one workbook per test set, each
//! with an "Excel Check" sheet that compares every exported formula, as the
//! application opening it computes it, with Unicel's value.
//!
//! ```text
//! cargo run -p unicel-core --example excel_check -- <output directory>
//! ```
//!
//! Open each file in Excel: cell B1 of the first sheet is the number of
//! formulas Excel computes differently (expected: 0), B3 reads ALL MATCH.

#[path = "../tests/excel_support/mod.rs"]
mod excel_support;

use unicel_core::formats::excel::write_plan_with_check;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(dir) = std::env::args().nth(1) else {
        eprintln!("usage: cargo run -p unicel-core --example excel_check -- <output directory>");
        std::process::exit(2);
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut total = 0;
    for (name, plan) in excel_support::check_plans() {
        let path = dir.join(format!("unicel_check_{name}.xlsx"));
        write_plan_with_check(&plan, &path)?;
        let formulas = excel_support::checked_formulas(&plan);
        total += formulas;
        println!("{}: {formulas} formulas", path.display());
    }
    println!("{total} formulas in all. In each file, B1 on the first sheet should be 0.");
    Ok(())
}
