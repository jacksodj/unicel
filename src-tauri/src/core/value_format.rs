//! How values read as text, shared by the cell model and the formula
//! engine (a leaf module: it depends on nothing else in `core`).

/// How a boolean reads as text: `TRUE` or `FALSE`, as in Excel.
pub fn boolean_text(value: bool) -> &'static str {
    if value {
        "TRUE"
    } else {
        "FALSE"
    }
}
