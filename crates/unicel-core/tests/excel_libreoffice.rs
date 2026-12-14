//! An independent oracle for the Excel export: LibreOffice recalculates the
//! exported workbook and every formula cell must come back with Unicel's
//! value.
//!
//! Needs `soffice` on PATH. Without it the test prints a notice and returns
//! (CI runners do not have LibreOffice); it is never ignored.

mod excel_support;

use excel_support::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use unicel_core::formats::excel::{
    write_plan, write_plan_with_check, ExportPlan, ExportValue, WriteOptions, CHECK_SHEET,
};

fn soffice() -> Option<PathBuf> {
    program_on_path("soffice")
}

const CSV_FILTER: &str =
    "csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,true,false,false,false,-1";

/// A LibreOffice user profile; `always_recalculate` sets "recalculation on
/// file load" for Excel files to "always".
fn profile(dir: &Path, always_recalculate: bool) -> PathBuf {
    let profile = dir.join("profile");
    let user = profile.join("user");
    std::fs::create_dir_all(&user).unwrap();
    if always_recalculate {
        std::fs::write(
            user.join("registrymodifications.xcu"),
            r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<item oor:path="/org.openoffice.Office.Calc/Formula/Load"><prop oor:name="OOXMLRecalcMode" oor:op="fuse"><value>0</value></prop></item>
</oor:items>
"#,
        )
        .unwrap();
    }
    profile
}

/// Convert an xlsx to one CSV per sheet and return the rows of `sheet`.
fn recalculated_sheet(
    soffice: &Path,
    xlsx: &Path,
    profile: &Path,
    sheet: &str,
) -> Vec<Vec<String>> {
    let out = xlsx.with_extension("csv-out");
    std::fs::create_dir_all(&out).unwrap();
    let status = Command::new(soffice)
        .arg(format!(
            "-env:UserInstallation=file://{}",
            profile.display()
        ))
        .args([
            "--headless",
            "--norestore",
            "--convert-to",
            CSV_FILTER,
            "--outdir",
        ])
        .arg(&out)
        .arg(xlsx)
        .output()
        .expect("run soffice");
    assert!(status.status.success(), "soffice failed: {status:?}");
    let stem = xlsx.file_stem().unwrap().to_string_lossy();
    let csv = out.join(format!("{stem}-{sheet}.csv"));
    let text = std::fs::read_to_string(&csv).unwrap_or_else(|e| {
        let listing: Vec<_> = std::fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        panic!("{}: {e}; LibreOffice wrote {listing:?}", csv.display())
    });
    parse_csv(&text)
}

/// A number as LibreOffice writes it, with the resolution it was written
/// at. LibreOffice formats the results of date and time functions as dates
/// and times, in its own format (`01/31/2024`) or, where the export gave
/// the cell a date or time number format, in that one (`2024-01-31`,
/// `2024-01-31 14:30:00`, `14:30:00`); those are read back as serial
/// numbers (days since 1899-12-30) to the second.
fn lo_number(text: &str) -> Option<(f64, f64)> {
    let text = text.trim();
    if let Ok(n) = text.parse::<f64>() {
        return Some((n, 0.0));
    }
    // Rates (IRR, RATE) are shown as percentages.
    if let Some(Ok(n)) = text.strip_suffix('%').map(str::parse::<f64>) {
        return Some((n / 100.0, 0.0));
    }
    let epoch = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?;
    let second = 1.0 / 86_400.0;
    let time = |t: &str| {
        chrono::NaiveTime::parse_from_str(t, "%I:%M:%S %p")
            .or_else(|_| chrono::NaiveTime::parse_from_str(t, "%H:%M:%S"))
            .ok()
            .map(|t| {
                use chrono::Timelike;
                f64::from(t.num_seconds_from_midnight()) / 86_400.0
            })
    };
    let day = |t: &str| {
        chrono::NaiveDate::parse_from_str(t, "%m/%d/%Y")
            .or_else(|_| chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d"))
            .ok()
    };
    if let Some(date) = day(text) {
        return Some(((date - epoch).num_days() as f64, 0.0));
    }
    if let Some((date, clock)) = text.split_once(' ') {
        if let Some(date) = day(date) {
            return Some(((date - epoch).num_days() as f64 + time(clock)?, second));
        }
    }
    time(text).map(|t| (t, second))
}

#[derive(Default, Debug)]
struct Comparison {
    compared: usize,
    mismatches: Vec<String>,
}

/// Compare every cell exported as a formula with LibreOffice's value.
fn compare(plan: &ExportPlan, sheet: usize, rows: &[Vec<String>]) -> Comparison {
    let mut result = Comparison::default();
    for c in &plan.sheets[sheet].cells {
        let Some(formula) = c.excel_formula() else {
            continue;
        };
        // A clock or random-number formula has no fixed value to compare.
        if c.is_volatile() {
            continue;
        }
        let got = rows
            .get(c.excel_row as usize)
            .and_then(|r| r.get(c.excel_col as usize))
            .cloned()
            .unwrap_or_default();
        let ok = match &c.value {
            // Agreement to nine significant digits, or to 1e-8 for results
            // that are zero but for rounding in the last places.
            ExportValue::Number(n) => lo_number(&got)
                .is_some_and(|(g, tolerance)| close(*n, g) || (n - g).abs() <= tolerance.max(1e-8)),
            ExportValue::Text(t) => &got == t,
            // LibreOffice writes a logical result as TRUE or FALSE.
            ExportValue::Boolean(b) => got.trim() == if *b { "TRUE" } else { "FALSE" },
            ExportValue::Error { .. } => got.starts_with('#') || got.starts_with("Err:"),
            ExportValue::Empty => got.is_empty(),
        };
        result.compared += 1;
        if !ok {
            result.mismatches.push(format!(
                "{} {:?} -> ={formula}: Unicel {:?}, LibreOffice {got:?}",
                c.address, c.formula, c.value
            ));
        }
    }
    result
}

#[test]
fn libreoffice_recalculates_the_export_to_unicels_values() {
    let Some(soffice) = soffice() else {
        println!("NOTICE: soffice is not on PATH; skipping the LibreOffice check");
        return;
    };
    let dir = scratch_dir("fidelity");
    let plan = fidelity_workbook().plan();
    let sheet_name = plan.sheets[0].name.clone();

    // 1. No cached results: LibreOffice has to calculate every formula.
    let xlsx = dir.join("uncached.xlsx");
    write_plan(
        &plan,
        &xlsx,
        WriteOptions {
            cached_results: false,
        },
    )
    .unwrap();
    let rows = recalculated_sheet(
        &soffice,
        &xlsx,
        &profile(&dir.join("a"), false),
        &sheet_name,
    );
    let uncached = compare(&plan, 0, &rows);

    // 2. Cached results, recalculation forced on load.
    let xlsx = dir.join("cached.xlsx");
    write_plan(&plan, &xlsx, WriteOptions::default()).unwrap();
    let rows = recalculated_sheet(&soffice, &xlsx, &profile(&dir.join("b"), true), &sheet_name);
    let forced = compare(&plan, 0, &rows);

    for (label, comparison) in [
        ("uncached", &uncached),
        ("cached + forced recalculation", &forced),
    ] {
        println!(
            "LibreOffice ({label}): compared {} formula cells, {} mismatches",
            comparison.compared,
            comparison.mismatches.len()
        );
        for m in &comparison.mismatches {
            println!("  MISMATCH {m}");
        }
    }
    assert!(uncached.compared >= 80, "{uncached:?}");
    assert!(uncached.mismatches.is_empty(), "{:#?}", uncached.mismatches);
    assert!(forced.mismatches.is_empty(), "{:#?}", forced.mismatches);
    std::fs::remove_dir_all(&dir).ok();
}

/// Proof that the comparison exercises the formulas, not the cached
/// results: a deliberately wrong cached value comes back recalculated.
#[test]
fn libreoffice_comparison_is_not_fooled_by_cached_results() {
    let Some(soffice) = soffice() else {
        println!("NOTICE: soffice is not on PATH; skipping the LibreOffice check");
        return;
    };
    let dir = scratch_dir("cached");
    let mut plan = fidelity_workbook().plan();
    let sheet_name = plan.sheets[0].name.clone();
    // E1 is =A1+A2 (1 m + 50 cm): Unicel shows 1.5. Cache a wrong 999.
    let e1 = plan.sheets[0]
        .cells
        .iter_mut()
        .find(|c| c.address.to_string() == "E1")
        .unwrap();
    assert!(e1.excel_formula().is_some());
    e1.value = ExportValue::Number(999.0);
    let (row, col) = (e1.excel_row as usize, e1.excel_col as usize);
    let xlsx = dir.join("wrong.xlsx");
    write_plan(&plan, &xlsx, WriteOptions::default()).unwrap();

    let default_rows = recalculated_sheet(
        &soffice,
        &xlsx,
        &profile(&dir.join("a"), false),
        &sheet_name,
    );
    let forced_rows =
        recalculated_sheet(&soffice, &xlsx, &profile(&dir.join("b"), true), &sheet_name);
    let default_value = default_rows[row][col].clone();
    let forced_value = forced_rows[row][col].clone();
    println!(
        "E1 with a cached 999: LibreOffice default settings show {default_value}, \
         forced recalculation shows {forced_value}"
    );
    assert_eq!(forced_value.parse::<f64>().ok(), Some(1.5));
    std::fs::remove_dir_all(&dir).ok();
}

/// Write each plan without cached results, let LibreOffice recalculate it
/// and compare every sheet. Returns (cells compared, mismatches).
fn check_with_libreoffice(
    soffice: &Path,
    label: &str,
    plans: &[(String, ExportPlan)],
) -> (usize, Vec<String>) {
    let dir = scratch_dir(label);
    let mut compared = 0;
    let mut mismatches = Vec::new();
    for (index, (name, plan)) in plans.iter().enumerate() {
        let xlsx = dir.join(format!("w{index}.xlsx"));
        write_plan(
            plan,
            &xlsx,
            WriteOptions {
                cached_results: false,
            },
        )
        .unwrap();
        let profile = profile(&dir.join(format!("p{index}")), true);
        for (sheet_index, sheet) in plan.sheets.iter().enumerate() {
            let rows = recalculated_sheet(soffice, &xlsx, &profile, &sheet.name);
            let comparison = compare(plan, sheet_index, &rows);
            println!(
                "LibreOffice {name}/{}: compared {} formula cells, {} mismatches",
                sheet.name,
                comparison.compared,
                comparison.mismatches.len()
            );
            for m in &comparison.mismatches {
                println!("  MISMATCH {m}");
            }
            compared += comparison.compared;
            mismatches.extend(comparison.mismatches);
        }
    }
    std::fs::remove_dir_all(&dir).ok();
    (compared, mismatches)
}

/// Formulas that read other sheets (quoted sheet names, conversions,
/// ranges, lookups, names), recalculated by LibreOffice on every sheet.
#[test]
fn libreoffice_agrees_on_cross_sheet_formulas() {
    let Some(soffice) = soffice() else {
        println!("NOTICE: soffice is not on PATH; skipping the LibreOffice check");
        return;
    };
    let plans = vec![("cross-sheet".to_string(), cross_sheet_workbook().plan())];
    let (compared, mismatches) = check_with_libreoffice(&soffice, "cross-sheet", &plans);
    assert_eq!(compared, 19, "every exported formula was compared");
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

/// Currency arithmetic at rates a user set: LibreOffice, on plain numbers
/// and the Conversions sheet's factors, recalculates Unicel's values.
#[test]
fn libreoffice_agrees_on_user_currency_rates() {
    let Some(soffice) = soffice() else {
        println!("NOTICE: soffice is not on PATH; skipping the LibreOffice check");
        return;
    };
    let plans = vec![("user rates".to_string(), user_rates_workbook().plan())];
    let (compared, mismatches) = check_with_libreoffice(&soffice, "user-rates", &plans);
    assert_eq!(compared, 11, "every exported formula was compared");
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

#[test]
fn libreoffice_agrees_on_the_example_workbooks() {
    let Some(soffice) = soffice() else {
        println!("NOTICE: soffice is not on PATH; skipping the LibreOffice check");
        return;
    };
    let (compared, mismatches) = check_with_libreoffice(&soffice, "examples", &example_plans());
    assert!(compared > 0);
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

/// Every registered function with deliberately awkward arguments,
/// recalculated by LibreOffice: every exported formula must come out as
/// Unicel's value. Calls whose result depends on the application (dates
/// before March 1900, tied modes, XLOOKUP) are exported in a portable form
/// or as values, so there is nothing to excuse here.
#[test]
fn libreoffice_agrees_on_every_registered_function() {
    let Some(soffice) = soffice() else {
        println!("NOTICE: soffice is not on PATH; skipping the LibreOffice check");
        return;
    };
    let plans = vec![("functions".to_string(), registry_workbook().0.plan())];
    let (compared, mismatches) = check_with_libreoffice(&soffice, "functions", &plans);
    println!(
        "registered functions: LibreOffice compared {compared} formula cells, {} differ",
        mismatches.len()
    );
    assert!(compared > 1000, "only {compared} cells were compared");
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

/// Date and money functions with realistic arguments, where LibreOffice
/// and Excel agree: every one must be exported as a formula and
/// recalculate to Unicel's value. (The all-functions test above feeds
/// dates such as serial 3, which are exported as values.)
#[test]
fn libreoffice_agrees_on_dates_and_money() {
    let Some(soffice) = soffice() else {
        println!("NOTICE: soffice is not on PATH; skipping the LibreOffice check");
        return;
    };
    let (plan, formulas) = dates_and_money_plan();
    let plans = vec![("dates and money".to_string(), plan)];
    let (compared, mismatches) = check_with_libreoffice(&soffice, "dates", &plans);
    assert_eq!(compared, formulas);
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

/// The self-checking export (the file to open in Excel): its own check
/// sheet, recalculated by LibreOffice, counts no failures, and does count
/// a planted wrong value.
#[test]
fn libreoffice_reads_the_self_check_sheet() {
    let Some(soffice) = soffice() else {
        println!("NOTICE: soffice is not on PATH; skipping the LibreOffice check");
        return;
    };
    let dir = scratch_dir("lo-check");
    let mut checked = 0;
    for (index, (name, plan)) in check_plans().into_iter().enumerate() {
        let xlsx = dir.join(format!("{name}.xlsx"));
        write_plan_with_check(&plan, &xlsx).unwrap();
        let profile = profile(&dir.join(format!("p{index}")), true);
        let rows = recalculated_sheet(&soffice, &xlsx, &profile, CHECK_SHEET);
        let (failed, total) = check_sheet_totals(&rows);
        println!("LibreOffice check sheet {name}: {failed} of {total} differ");
        assert_eq!(total, checked_formulas(&plan), "{name}");
        assert_eq!(failed, 0, "{name}");
        assert_eq!(rows[2][1], "ALL MATCH", "{name}");
        checked += total;
    }
    assert!(checked > 2000, "{checked}");

    let mut plan = fidelity_workbook().plan();
    let e1 = plan.sheets[0]
        .cells
        .iter_mut()
        .find(|c| c.address.to_string() == "E1")
        .unwrap();
    e1.value = ExportValue::Number(999.0);
    let xlsx = dir.join("wrong.xlsx");
    write_plan_with_check(&plan, &xlsx).unwrap();
    let rows = recalculated_sheet(
        &soffice,
        &xlsx,
        &profile(&dir.join("pw"), true),
        CHECK_SHEET,
    );
    assert_eq!(check_sheet_totals(&rows).0, 1);
    assert_eq!(rows[2][1], "DIFFERENCES FOUND");
    std::fs::remove_dir_all(&dir).ok();
}
