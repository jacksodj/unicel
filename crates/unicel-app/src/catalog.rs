//! Lists that do not depend on the open document: the units the library
//! knows and the example workbooks the app offers.

use crate::dto::unit_library;
use crate::error::CommandError;
use unicel_core::display::{self, UnitGroup};

/// Every unit of the library, grouped by dimension, with a label each, for
/// the unit preferences (see `unicel_core::display::unit_groups`).
pub fn list_units() -> Vec<UnitGroup> {
    display::unit_groups(unit_library())
}

/// The example workbooks the app offers, as `(file name, title)`. The files
/// are bundled from `src-tauri/examples` (`tauri.conf.json` resources); a
/// test in the shell (`src-tauri/src/resources.rs`) checks that every one
/// listed exists there.
pub fn example_workbooks() -> Vec<(String, String)> {
    [
        (
            "unit_conversion_tutorial.usheet",
            "Unit Conversion Tutorial",
        ),
        ("aws_cost_estimator.usheet", "AWS Cost Estimator"),
        ("construction_estimator.usheet", "Construction Estimator"),
        (
            "investment_portfolio.usheet",
            "Investment Portfolio Tracker",
        ),
        (
            "formula_functions_showcase.usheet",
            "Formula Functions Showcase",
        ),
    ]
    .into_iter()
    .map(|(file, title)| (file.to_string(), title.to_string()))
    .collect()
}

/// Check a file name asked for by `get_example_workbook_path`: a bare file
/// name, so a request cannot reach outside the examples folder.
pub fn validate_example_filename(filename: &str) -> Result<(), CommandError> {
    let bare = !filename.is_empty()
        && !filename.contains('/')
        && !filename.contains('\\')
        && !filename.contains("..")
        && !filename.contains(':')
        && {
            let mut components = std::path::Path::new(filename).components();
            matches!(components.next(), Some(std::path::Component::Normal(_)))
                && components.next().is_none()
        };
    if bare {
        Ok(())
    } else {
        Err(CommandError::invalid_input(format!(
            "Invalid example file name: {}",
            filename
        )))
    }
}
