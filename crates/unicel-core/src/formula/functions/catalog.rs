//! Renders the function catalogue (`docs/FUNCTIONS.md`) from the registry
//! and the Excel baseline, so the document cannot drift from the code.

use super::baseline::{self, CORE_FUNCTIONS};
use super::{Arity, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use std::fmt::Write;

const CATEGORIES: &[Category] = &[
    Category::Math,
    Category::Aggregate,
    Category::Statistical,
    Category::Logical,
    Category::Information,
    Category::Text,
    Category::Lookup,
    Category::Financial,
    Category::DateTime,
    Category::Units,
];

fn excel_note(export: ExcelExport) -> String {
    match export {
        ExcelExport::Native => "Same function".to_string(),
        ExcelExport::Renamed(name) => format!("Exported as `{}`", name),
        ExcelExport::Operator(op) => format!("Exported as the `{}` operator", op),
        ExcelExport::Custom => "Rewritten by the exporter".to_string(),
        ExcelExport::ValueOnly => "Exported as its value".to_string(),
    }
}

fn arity_note(arity: Arity) -> String {
    arity.describe()
}

/// The catalogue for the standard registry, as Markdown.
pub fn markdown() -> String {
    markdown_for(FunctionRegistry::standard())
}

/// The catalogue for any registry, as Markdown.
pub fn markdown_for(registry: &FunctionRegistry) -> String {
    let mut out = String::new();
    let specs = registry.specs();
    let missing = baseline::missing(registry);
    let implemented = CORE_FUNCTIONS.len() - missing.len();

    // `write!` to a String cannot fail.
    let _ = writeln!(out, "# Formula functions\n");
    let _ = writeln!(
        out,
        "Generated from the function registry by `cargo run -p unicel-core --example function_catalog`. \
         Do not edit by hand; a test fails when this file is out of date.\n"
    );
    let _ = writeln!(
        out,
        "Unicel provides {} functions. {} of the {} functions in the Excel baseline are implemented.\n",
        specs.len(),
        implemented,
        CORE_FUNCTIONS.len()
    );

    let _ = writeln!(out, "## Excel baseline\n");
    let _ = writeln!(
        out,
        "The baseline is the set of Excel functions needed for everyday spreadsheet work \
         (`crates/unicel-core/src/formula/functions/baseline.rs`).\n"
    );
    let _ = writeln!(out, "| Category | Implemented | Missing |");
    let _ = writeln!(out, "| --- | --- | --- |");
    for category in CATEGORIES {
        let names: Vec<&str> = CORE_FUNCTIONS
            .iter()
            .filter(|(_, c)| c == category)
            .map(|(name, _)| *name)
            .collect();
        if names.is_empty() {
            continue;
        }
        let (have, lack): (Vec<&str>, Vec<&str>) =
            names.iter().partition(|name| registry.contains(name));
        let cell = |names: &[&str]| {
            if names.is_empty() {
                "none".to_string()
            } else {
                names.join(", ")
            }
        };
        let _ = writeln!(
            out,
            "| {} | {} | {} |",
            category.label(),
            cell(&have),
            cell(&lack)
        );
    }

    let _ = writeln!(out, "\n## Reference\n");
    let _ = writeln!(
        out,
        "Every value is a number with a unit. The Units column says how a function's \
         result unit follows from its arguments.\n"
    );
    for category in CATEGORIES {
        let in_category: Vec<&&FunctionSpec> =
            specs.iter().filter(|s| s.category == *category).collect();
        if in_category.is_empty() {
            continue;
        }
        let _ = writeln!(out, "### {}\n", category.label());
        let _ = writeln!(
            out,
            "| Function | Description | Units | Arguments | Excel export |"
        );
        let _ = writeln!(out, "| --- | --- | --- | --- | --- |");
        for spec in in_category {
            let aliases = if spec.aliases.is_empty() {
                String::new()
            } else {
                format!(" (also `{}`)", spec.aliases.join("`, `"))
            };
            let _ = writeln!(
                out,
                "| `{}`{} | {} | {} | {} | {} |",
                spec.signature,
                aliases,
                spec.summary,
                spec.units,
                arity_note(spec.arity),
                excel_note(spec.excel)
            );
        }
        let _ = writeln!(out);
    }

    out
}
