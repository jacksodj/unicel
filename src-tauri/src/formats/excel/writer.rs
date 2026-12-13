//! Write an [`ExportPlan`] to an xlsx file with `rust_xlsxwriter`.

use super::plan::{ExportPlan, ExportValue, PlannedCell};
use super::ExcelError;
use crate::core::cell::boolean_text;
use rust_xlsxwriter::{Color, Format, Formula, Note, Workbook as XlsxWorkbook, Worksheet};
use std::path::Path;

/// Options for [`write_plan`].
#[derive(Debug, Clone, Copy)]
pub struct WriteOptions {
    /// Store Unicel's value as each formula's cached result, so viewers that
    /// do not recalculate show the right number. With `false` the cached
    /// results are left empty, which makes LibreOffice recalculate.
    pub cached_results: bool,
}

impl Default for WriteOptions {
    fn default() -> Self {
        Self {
            cached_results: true,
        }
    }
}

/// Write a plan to `path`.
pub fn write_plan(
    plan: &ExportPlan,
    path: impl AsRef<Path>,
    options: WriteOptions,
) -> Result<(), ExcelError> {
    write(plan, path.as_ref(), options, false)
}

/// The name of the sheet [`write_plan_with_check`] adds.
pub const CHECK_SHEET: &str = "Excel Check";

/// Write a plan to `path` as a workbook that checks itself: a first sheet,
/// [`CHECK_SHEET`], lists every exported formula with Unicel's value beside
/// the value the spreadsheet application computes, marks each `OK` or
/// `FAIL`, and counts the failures in `B1` (`B2` is the number checked).
/// Formulas carry no cached results, so the application has to calculate
/// them. Opening the file in Excel and reading `B1` verifies the export
/// there.
pub fn write_plan_with_check(plan: &ExportPlan, path: impl AsRef<Path>) -> Result<(), ExcelError> {
    let options = WriteOptions {
        cached_results: false,
    };
    write(plan, path.as_ref(), options, true)
}

fn write(
    plan: &ExportPlan,
    path: &Path,
    options: WriteOptions,
    check: bool,
) -> Result<(), ExcelError> {
    let mut xlsx = XlsxWorkbook::new();

    if check {
        xlsx.push_worksheet(create_check_sheet(plan)?);
    }

    let mut warning_sheet = create_warning_sheet()?;
    warning_sheet.set_name("⚠️ READ THIS FIRST")?;
    xlsx.push_worksheet(warning_sheet);

    let formula_format = Format::new().set_font_color(Color::Blue).set_italic();
    let value_only_format = Format::new()
        .set_font_color(Color::RGB(0xB45F06))
        .set_italic();

    for sheet in &plan.sheets {
        let mut worksheet = Worksheet::new();
        worksheet.set_name(&sheet.name)?;
        if !options.cached_results {
            worksheet.set_formula_result_default("");
        }
        for cell in &sheet.cells {
            write_cell(
                &mut worksheet,
                cell,
                options,
                &formula_format,
                &value_only_format,
            )?;
        }
        xlsx.push_worksheet(worksheet);
    }

    if !plan.conversions.is_empty() {
        xlsx.push_worksheet(create_conversions_sheet(plan)?);
        for (index, entry) in plan.conversions.iter().enumerate() {
            let row = index + 2; // 1-based, after the header
            xlsx.define_name(entry.multiplier_name(), &format!("=Conversions!$B${row}"))?;
            if entry.has_offset() {
                xlsx.define_name(entry.offset_name(), &format!("=Conversions!$C${row}"))?;
            }
        }
    }

    for name in &plan.defined_names {
        xlsx.define_name(&name.name, &name.refers_to)?;
    }

    let has_notes = plan
        .sheets
        .iter()
        .flat_map(|s| &s.cells)
        .any(|c| !c.unit.is_empty() || c.note().is_some());
    if has_notes || !plan.defined_names.is_empty() || !plan.skipped_names.is_empty() {
        xlsx.push_worksheet(create_metadata_sheet(plan)?);
    }

    xlsx.save(path)?;
    Ok(())
}

fn write_cell(
    worksheet: &mut Worksheet,
    cell: &PlannedCell,
    options: WriteOptions,
    formula_format: &Format,
    value_only_format: &Format,
) -> Result<(), ExcelError> {
    // A date or time gets the Excel number format that shows it the way
    // Unicel does; the value and the formula are unchanged.
    let date_code = cell.format.excel_code();
    let with_date = |format: &Format| match date_code {
        Some(code) => format.clone().set_num_format(code),
        None => format.clone(),
    };
    let formula_format = &with_date(formula_format);
    let value_only_format = &with_date(value_only_format);
    let date_format = date_code.map(|code| Format::new().set_num_format(code));
    let (row, col) = (cell.excel_row, cell.excel_col);
    if let Some(formula) = cell.excel_formula() {
        let mut formula = Formula::new(formula);
        if options.cached_results {
            formula = formula.set_result(cached_result(&cell.value));
        }
        worksheet.write_formula_with_format(row, col, formula, formula_format)?;
    } else {
        let format = match &cell.translation {
            Some(_) => Some(value_only_format),
            None => date_format.as_ref(),
        };
        match (&cell.value, format) {
            (ExportValue::Empty, _) => {}
            (ExportValue::Number(n), Some(f)) => {
                worksheet.write_number_with_format(row, col, *n, f)?;
            }
            (ExportValue::Number(n), None) => {
                worksheet.write_number(row, col, *n)?;
            }
            (ExportValue::Text(t), Some(f)) => {
                worksheet.write_string_with_format(row, col, t, f)?;
            }
            (ExportValue::Text(t), None) => {
                worksheet.write_string(row, col, t)?;
            }
            (ExportValue::Boolean(b), Some(f)) => {
                worksheet.write_boolean_with_format(row, col, *b, f)?;
            }
            (ExportValue::Boolean(b), None) => {
                worksheet.write_boolean(row, col, *b)?;
            }
            // An error constant, so Excel treats the cell as an error (as
            // Unicel does) rather than as text.
            (ExportValue::Error { code, .. }, f) => {
                let formula = Formula::new(code).set_result(code);
                match f {
                    Some(f) => worksheet.write_formula_with_format(row, col, formula, f)?,
                    None => worksheet.write_formula(row, col, formula)?,
                };
            }
        }
    }
    if !cell.unit.is_empty() {
        worksheet.write_string(row, col + 1, &cell.unit)?;
    }
    if let Some(compatibility) = &cell.compatibility {
        // A note on the cell itself, where the reader will meet it.
        let note = Note::new(format!("Compatibility: {compatibility}")).add_author_prefix(false);
        worksheet.insert_note(row, col, &note)?;
    }
    Ok(())
}

/// The self-check sheet: see [`write_plan_with_check`].
fn create_check_sheet(plan: &ExportPlan) -> Result<Worksheet, ExcelError> {
    const FIRST: u32 = 5; // 0-based row of the first checked formula
    let mut sheet = Worksheet::new();
    sheet.set_name(CHECK_SHEET)?;
    sheet.set_formula_result_default("");
    let bold = Format::new().set_bold();

    let checked: Vec<(&str, &PlannedCell)> = plan
        .sheets
        .iter()
        .flat_map(|s| s.cells.iter().map(move |c| (s.name.as_str(), c)))
        // A clock or random-number formula has no fixed value to compare.
        .filter(|(_, c)| c.excel_formula().is_some() && !c.is_volatile())
        .filter(|(_, c)| match &c.value {
            ExportValue::Empty => false,
            // A control character is stored escaped in the file, which not
            // every application reads back; there is nothing portable to
            // compare it with.
            ExportValue::Text(text) => !text.chars().any(char::is_control),
            _ => true,
        })
        .collect();
    let last = FIRST + checked.len().max(1) as u32; // 1-based last row
    let checks = format!("G{}:G{last}", FIRST + 1);

    sheet.write_string_with_format(0, 0, "Formulas computed differently from Unicel", &bold)?;
    sheet.write_formula(0, 1, Formula::new(format!("=COUNTIF({checks},\"FAIL\")")))?;
    sheet.write_string_with_format(1, 0, "Formulas checked", &bold)?;
    sheet.write_formula(
        1,
        1,
        Formula::new(format!(
            "=COUNTIF({checks},\"OK\")+COUNTIF({checks},\"FAIL\")"
        )),
    )?;
    sheet.write_string_with_format(2, 0, "Result", &bold)?;
    sheet.write_formula(
        2,
        1,
        Formula::new("=IF(B1=0,\"ALL MATCH\",\"DIFFERENCES FOUND\")"),
    )?;
    sheet.write_string_with_format(3, 0, "First differing row on this sheet", &bold)?;
    sheet.write_formula(
        3,
        1,
        Formula::new(format!(
            "=IFERROR(MATCH(\"FAIL\",{checks},0)+{FIRST},\"none\")"
        )),
    )?;
    for (col, title) in [
        "Sheet",
        "Cell",
        "Unicel formula",
        "Exported formula",
        "Unicel value",
        "Computed here",
        "Check",
    ]
    .iter()
    .enumerate()
    {
        sheet.write_string_with_format(FIRST - 1, col as u16, *title, &bold)?;
    }

    for (index, (sheet_name, cell)) in checked.iter().enumerate() {
        let row = FIRST + index as u32;
        let n = row + 1; // 1-based
        sheet.write_string(row, 0, *sheet_name)?;
        sheet.write_string(row, 1, &cell.excel_ref)?;
        sheet.write_string(row, 2, cell.formula.as_deref().unwrap_or_default())?;
        let exported = cell.excel_formula().unwrap_or_default();
        sheet.write_string(row, 3, format!("={exported}"))?;
        let quoted = sheet_name.replace('\'', "''");
        let direct = format!("'{quoted}'!{}", cell.excel_ref);
        sheet.write_formula(row, 5, Formula::new(format!("={direct}")))?;
        let test = match &cell.value {
            ExportValue::Number(value) => {
                sheet.write_number(row, 4, *value)?;
                // Nine significant digits, or 1e-8 for results that are
                // zero but for rounding (the tolerance the tests use).
                format!("IF(ISNUMBER(F{n}),ABS(F{n}-E{n})<=MAX(1E-8,1E-9*ABS(E{n})),FALSE)")
            }
            // An empty text is tested on the cell itself: read through a
            // reference, some applications turn it into 0.
            ExportValue::Text(text) if text.is_empty() => {
                format!("IF(ISERROR({direct}),FALSE,LEN({direct})=0)")
            }
            ExportValue::Text(text) => {
                sheet.write_string(row, 4, text)?;
                format!("IF(ISTEXT(F{n}),EXACT(F{n},E{n}),FALSE)")
            }
            ExportValue::Boolean(value) => {
                sheet.write_boolean(row, 4, *value)?;
                format!("IF(ISLOGICAL(F{n}),F{n}=E{n},FALSE)")
            }
            ExportValue::Error { code, .. } => {
                sheet.write_string(row, 4, code)?;
                format!("ISERROR(F{n})")
            }
            ExportValue::Empty => continue,
        };
        sheet.write_formula(row, 6, Formula::new(format!("=IF({test},\"OK\",\"FAIL\")")))?;
    }
    sheet.set_column_width(0, 44)?;
    sheet.set_column_width(2, 36)?;
    sheet.set_column_width(3, 36)?;
    sheet.set_column_width(4, 18)?;
    sheet.set_column_width(5, 18)?;
    Ok(sheet)
}

fn cached_result(value: &ExportValue) -> String {
    match value {
        ExportValue::Empty => String::new(),
        ExportValue::Number(n) => n.to_string(),
        ExportValue::Text(t) => t.clone(),
        ExportValue::Boolean(b) => boolean_text(*b).to_string(),
        ExportValue::Error { code, .. } => code.clone(),
    }
}

/// The `Conversions` sheet: one row per factor, referenced by defined names.
fn create_conversions_sheet(plan: &ExportPlan) -> Result<Worksheet, ExcelError> {
    let mut sheet = Worksheet::new();
    sheet.set_name("Conversions")?;

    let header_format = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0x4CAF50))
        .set_font_color(Color::White);

    let headers = [
        "Name",
        "Multiplier",
        "Offset",
        "From Unit",
        "To Unit",
        "Description",
    ];
    for (col, header) in headers.iter().enumerate() {
        sheet.write_string_with_format(0, col as u16, *header, &header_format)?;
    }

    for (index, entry) in plan.conversions.iter().enumerate() {
        let row = (index + 1) as u32;
        sheet.write_string(row, 0, &entry.name)?;
        // Full precision: the formulas compute with these cells.
        sheet.write_number(row, 1, entry.multiplier)?;
        sheet.write_number(row, 2, entry.offset)?;
        sheet.write_string(row, 3, &entry.from_unit)?;
        sheet.write_string(row, 4, &entry.to_unit)?;
        sheet.write_string(row, 5, &entry.description)?;
    }

    for (col, width) in [20, 15, 15, 12, 12, 60].iter().enumerate() {
        sheet.set_column_width(col as u16, *width)?;
    }
    Ok(sheet)
}

/// The first sheet: what the export does and does not keep.
fn create_warning_sheet() -> Result<Worksheet, ExcelError> {
    let mut sheet = Worksheet::new();

    let header_format = Format::new()
        .set_bold()
        .set_font_size(16)
        .set_background_color(Color::RGB(0xFF6B6B));
    let bold = Format::new().set_bold();

    let lines: &[(&str, bool)] = &[
        ("This Excel file was exported from Unicel, a unit-aware spreadsheet.", false),
        ("Excel does NOT support units, so:", false),
        ("", false),
        ("1. Each Unicel column becomes two Excel columns: the value, then its unit", true),
        ("   - Numbers are plain values in the unit shown to their right (e.g. 100 and \"m\")", false),
        ("   - Unicel column B is Excel column C, column C is Excel column E, and so on", false),
        ("", false),
        ("2. Formula cells (blue italic) are Excel formulas that compute Unicel's numbers", true),
        ("   - Each formula works on the raw numbers and applies any unit conversion explicitly", false),
        ("   - Every exported formula was checked to give the value Unicel shows", false),
        ("   - Formulas Excel cannot reproduce are written as values (orange italic);", false),
        ("     the \"Unit Metadata\" sheet says why for each one", false),
        ("", false),
        ("3. See the \"Conversions\" sheet for unit conversion factors", true),
        ("   - Simple conversions: value × multiplier (e.g. centimetres to metres)", false),
        ("   - Temperature conversions: value × multiplier + offset (e.g. Celsius to Fahrenheit)", false),
        ("   - Formulas use them through names (e.g. =A1*c_to_f_m+c_to_f_o)", false),
        ("   - Editing a factor updates every formula that uses it", false),
        ("", false),
        ("4. Named ranges are exported as Excel names", true),
        ("   - User-defined names (like 'revenue', 'tax_rate') can be used in Excel formulas", false),
        ("", false),
        ("5. The \"Unit Metadata\" sheet lists units, original formulas and notes", true),
        ("   - The Unicel formula behind each formula cell, and its Excel translation", false),
        ("   - Warnings Unicel showed (for example units that could not be reconciled)", false),
        ("   - All named ranges and their cells", false),
        ("", false),
        ("⚠️ WARNING: Changes made in Excel cannot be imported back to Unicel", false),
        ("This is a ONE-WAY export for sharing data only.", false),
        ("", false),
        ("To preserve full unit information, use Unicel's native .usheet format.", true),
    ];

    sheet.write_string_with_format(
        0,
        0,
        "⚠️ IMPORTANT: Unit Information Lost in Excel Export",
        &header_format,
    )?;
    for (index, (text, is_bold)) in lines.iter().enumerate() {
        let row = (index + 2) as u32;
        if *is_bold {
            sheet.write_string_with_format(row, 0, *text, &bold)?;
        } else if !text.is_empty() {
            sheet.write_string(row, 0, *text)?;
        }
    }
    sheet.set_column_width(0, 90)?;
    Ok(sheet)
}

/// The metadata sheet: units, formulas and notes per cell, and the names.
fn create_metadata_sheet(plan: &ExportPlan) -> Result<Worksheet, ExcelError> {
    let mut sheet = Worksheet::new();
    sheet.set_name("Unit Metadata")?;

    let header_format = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0xD3D3D3));
    let section_format = Format::new()
        .set_bold()
        .set_font_size(14)
        .set_background_color(Color::RGB(0x4CAF50))
        .set_font_color(Color::White);

    let mut row = 0u32;
    sheet.write_string_with_format(row, 0, "Cells", &section_format)?;
    row += 1;
    for (col, header) in [
        "Sheet",
        "Unicel Cell",
        "Excel Cell",
        "Unit",
        "Unicel Formula",
        "Exported As",
        "Note",
    ]
    .iter()
    .enumerate()
    {
        sheet.write_string_with_format(row, col as u16, *header, &header_format)?;
    }
    row += 1;

    for planned in &plan.sheets {
        for cell in &planned.cells {
            let note = cell.note();
            if cell.unit.is_empty() && note.is_none() {
                continue;
            }
            let exported = match (&cell.translation, cell.excel_formula()) {
                (_, Some(_)) => "Formula",
                (Some(_), None) => "Value",
                (None, None) => "Value",
            };
            sheet.write_string(row, 0, &planned.name)?;
            sheet.write_string(row, 1, cell.address.to_string())?;
            sheet.write_string(row, 2, &cell.excel_ref)?;
            sheet.write_string(row, 3, &cell.unit)?;
            sheet.write_string(row, 4, cell.formula.as_deref().unwrap_or(""))?;
            sheet.write_string(row, 5, exported)?;
            sheet.write_string(row, 6, note.unwrap_or_default())?;
            row += 1;
        }
    }

    if !plan.defined_names.is_empty() || !plan.skipped_names.is_empty() {
        row += 1;
        sheet.write_string_with_format(row, 0, "Named Ranges", &section_format)?;
        row += 1;
        for (col, header) in ["Name", "Refers To", "Excel Reference", "Note"]
            .iter()
            .enumerate()
        {
            sheet.write_string_with_format(row, col as u16, *header, &header_format)?;
        }
        row += 1;
        for name in &plan.defined_names {
            sheet.write_string(row, 0, &name.name)?;
            sheet.write_string(row, 1, name.address.to_string())?;
            sheet.write_string(row, 2, &name.refers_to)?;
            row += 1;
        }
        for (name, reason) in &plan.skipped_names {
            sheet.write_string(row, 0, name)?;
            sheet.write_string(row, 3, format!("Not exported: {reason}"))?;
            row += 1;
        }
    }

    for (col, width) in [15, 12, 12, 15, 30, 12, 80].iter().enumerate() {
        sheet.set_column_width(col as u16, *width)?;
    }
    Ok(sheet)
}
