//! The file name an export to the platform's export folder is written
//! under (`AppState::export_to_excel_folder`).

/// The longest file stem [`excel_file_name`] keeps, in characters. File
/// systems allow 255 bytes; this leaves room for the extension and for
/// multi-byte characters.
const MAX_STEM_CHARS: usize = 100;

/// The stem used when the workbook name leaves nothing usable.
const FALLBACK_STEM: &str = "Workbook";

/// The `.xlsx` file name for a workbook called `workbook_name`: characters
/// that are not allowed in file names on iOS, macOS or Windows (`/ \ : * ?
/// " < > |` and control characters) become `_`, surrounding spaces and dots
/// are dropped, a long name is shortened, and an empty result becomes
/// `Workbook`. The same workbook name always gives the same file name, so
/// exporting a workbook again replaces its earlier export.
pub fn excel_file_name(workbook_name: &str) -> String {
    let cleaned: String = workbook_name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.');
    let stem: String = trimmed.chars().take(MAX_STEM_CHARS).collect();
    let stem = stem.trim_end_matches(|c: char| c.is_whitespace() || c == '.');
    if stem.is_empty() {
        format!("{FALLBACK_STEM}.xlsx")
    } else {
        format!("{stem}.xlsx")
    }
}

#[cfg(test)]
mod tests {
    use super::excel_file_name;

    #[test]
    fn a_plain_name_gets_the_extension() {
        assert_eq!(excel_file_name("Budget 2027"), "Budget 2027.xlsx");
        assert_eq!(excel_file_name("shared (1)"), "shared (1).xlsx");
        assert_eq!(excel_file_name("Café ☕ costs"), "Café ☕ costs.xlsx");
    }

    #[test]
    fn characters_not_allowed_in_file_names_are_replaced() {
        assert_eq!(
            excel_file_name("a/b\\c:d*e?f\"g<h>i|j"),
            "a_b_c_d_e_f_g_h_i_j.xlsx"
        );
        assert_eq!(excel_file_name("line\nbreak\ttab"), "line_break_tab.xlsx");
        // A name cannot climb out of the export folder.
        assert_eq!(excel_file_name("../../secret"), "_.._secret.xlsx");
    }

    #[test]
    fn surrounding_spaces_and_dots_are_dropped() {
        assert_eq!(excel_file_name("  report.  "), "report.xlsx");
        assert_eq!(excel_file_name(".hidden"), "hidden.xlsx");
    }

    #[test]
    fn an_empty_name_becomes_workbook() {
        assert_eq!(excel_file_name(""), "Workbook.xlsx");
        assert_eq!(excel_file_name(" . "), "Workbook.xlsx");
    }

    #[test]
    fn a_long_name_is_shortened_on_a_character_boundary() {
        let long = "é".repeat(300);
        let name = excel_file_name(&long);
        assert_eq!(name, format!("{}.xlsx", "é".repeat(100)));
        assert!(name.len() < 255);
    }
}
