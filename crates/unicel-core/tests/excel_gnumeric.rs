//! A second independent oracle for the Excel export: Gnumeric recalculates
//! the exported workbook and every formula cell must come back with Unicel's
//! value. Gnumeric shares no code with LibreOffice (see
//! `excel_libreoffice.rs`), so agreement of both with Unicel is agreement of
//! three separate implementations of the Excel formula language.
//!
//! Needs `ssconvert` (part of Gnumeric) on PATH. Without it each test prints
//! a notice and returns; it is never ignored.

mod excel_support;

use excel_support::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use unicel_core::formats::excel::{
    write_plan, write_plan_with_check, ExportPlan, ExportValue, WriteOptions, CHECK_SHEET,
};

fn ssconvert() -> Option<PathBuf> {
    program_on_path("ssconvert")
}

const NOTICE: &str = "NOTICE: ssconvert is not on PATH; skipping the Gnumeric check";

/// Recalculate an xlsx with Gnumeric and return the rows of each named
/// sheet. Values are written raw (unformatted), so dates come back as serial
/// numbers.
fn recalculated_sheets(ssconvert: &Path, xlsx: &Path, sheets: &[&str]) -> Vec<Vec<Vec<String>>> {
    let out = xlsx.with_extension("csv-out");
    std::fs::create_dir_all(&out).unwrap();
    let output = Command::new(ssconvert)
        .args([
            "--recalc",
            "--export-file-per-sheet",
            "--export-type=Gnumeric_stf:stf_assistant",
            "--export-options=separator=, format=raw quoting-mode=auto",
        ])
        .arg(xlsx)
        .arg(out.join("%s.csv"))
        // Gnumeric is a GTK program: keep it from looking for a display.
        .env_remove("DISPLAY")
        .output()
        .expect("run ssconvert");
    assert!(output.status.success(), "ssconvert failed: {output:?}");
    sheets
        .iter()
        .map(|sheet| {
            let csv = out.join(format!("{sheet}.csv"));
            let text = std::fs::read_to_string(&csv).unwrap_or_else(|e| {
                let listing: Vec<_> = std::fs::read_dir(&out)
                    .unwrap()
                    .map(|e| e.unwrap().file_name())
                    .collect();
                panic!("{}: {e}; Gnumeric wrote {listing:?}", csv.display())
            });
            parse_csv(&text)
        })
        .collect()
}

#[derive(Default, Debug)]
struct Comparison {
    compared: usize,
    mismatches: Vec<String>,
    /// Cells where Gnumeric is known to differ from Excel, by reason.
    deviations: BTreeMap<&'static str, usize>,
}

/// Places where Gnumeric 1.12 does not follow Excel. In each, Unicel and
/// LibreOffice agree with what Microsoft documents for Excel, and Gnumeric
/// gives the specific other answer named here; anything else is a mismatch.
/// The tests assert how many cells each rule excuses, so a new disagreement
/// cannot hide behind one.
fn gnumeric_deviation(
    unicel_formula: &str,
    value: &ExportValue,
    got: &str,
) -> Option<&'static str> {
    let function = unicel_formula
        .trim_start_matches('=')
        .split('(')
        .next()
        .unwrap_or_default();
    let got_number = got.trim().parse::<f64>().ok();
    match (function, value) {
        // Excel: MAXIFS/MINIFS return 0 when no cell meets the criteria.
        ("MAXIFS" | "MINIFS", ExportValue::Number(n)) if *n == 0.0 && got == "#DIV/0!" => {
            Some("MAXIFS/MINIFS with no match: Excel 0, Gnumeric #DIV/0!")
        }
        // Excel: FACT truncates a fractional argument; Gnumeric uses gamma.
        ("FACT", ExportValue::Number(n)) if n.fract() == 0.0 && got_number.is_some() => {
            Some("FACT of a fraction: Excel truncates, Gnumeric interpolates")
        }
        // Excel: GCD/LCM truncate their arguments (0.05 becomes 0).
        ("GCD" | "LCM", ExportValue::Number(n)) if *n == 0.0 && got == "#NUM!" => {
            Some("GCD/LCM of a fraction below 1: Excel 0, Gnumeric #NUM!")
        }
        // Excel: RANK of a number that is not in the list is #N/A.
        ("RANK", ExportValue::Error { code, .. }) if code == "#N/A" && got_number.is_some() => {
            Some("RANK of a number not in the list: Excel #N/A, Gnumeric a rank")
        }
        // Excel: INDEX(cell, 1) is the cell; Gnumeric wants both indexes.
        ("INDEX" | "XLOOKUP", ExportValue::Number(_)) if got == "#REF!" => {
            Some("INDEX into a single cell with one index: Excel the cell, Gnumeric #REF!")
        }
        _ => None,
    }
}

/// Compare every cell exported as a formula with Gnumeric's value.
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
            ExportValue::Number(n) => got
                .trim()
                .parse::<f64>()
                .is_ok_and(|g| close(*n, g) || (n - g).abs() <= 1e-8),
            ExportValue::Text(t) => &got == t,
            // Gnumeric writes a logical result as TRUE or FALSE.
            ExportValue::Boolean(b) => got.trim() == if *b { "TRUE" } else { "FALSE" },
            ExportValue::Error { .. } => got.starts_with('#'),
            ExportValue::Empty => got.is_empty(),
        };
        result.compared += 1;
        let known = (!ok)
            .then(|| gnumeric_deviation(c.formula.as_deref().unwrap_or_default(), &c.value, &got))
            .flatten();
        if let Some(reason) = known {
            // Every cell excused here carries a compatibility note in the
            // exported file, so a reader is told as well.
            assert!(
                c.compatibility.is_some(),
                "{} {:?} differs in Gnumeric ({reason}) but has no compatibility note",
                c.address,
                c.formula
            );
            *result.deviations.entry(reason).or_default() += 1;
        } else if !ok {
            result.mismatches.push(format!(
                "{} {:?} -> ={formula}: Unicel {:?}, Gnumeric {got:?}",
                c.address, c.formula, c.value
            ));
        }
    }
    result
}

/// Write each plan, let Gnumeric recalculate it and compare every sheet.
/// Returns the totals over all of them.
fn check_with_gnumeric(
    ssconvert: &Path,
    label: &str,
    plans: &[(String, ExportPlan)],
    options: WriteOptions,
) -> Outcome {
    let dir = scratch_dir(label);
    let mut outcome = Outcome::default();
    for (index, (name, plan)) in plans.iter().enumerate() {
        let xlsx = dir.join(format!("w{index}.xlsx"));
        write_plan(plan, &xlsx, options).unwrap();
        let names: Vec<&str> = plan.sheets.iter().map(|s| s.name.as_str()).collect();
        let sheets = recalculated_sheets(ssconvert, &xlsx, &names);
        for (sheet_index, sheet) in plan.sheets.iter().enumerate() {
            let comparison = compare(plan, sheet_index, &sheets[sheet_index]);
            println!(
                "Gnumeric {name}/{}: compared {} formula cells, {} mismatches",
                sheet.name,
                comparison.compared,
                comparison.mismatches.len()
            );
            for m in &comparison.mismatches {
                println!("  MISMATCH {m}");
            }
            outcome.compared += comparison.compared;
            outcome.mismatches.extend(comparison.mismatches);
            for (reason, count) in comparison.deviations {
                println!("  {count} known Gnumeric deviation(s): {reason}");
                *outcome.deviations.entry(reason).or_default() += count;
            }
        }
    }
    std::fs::remove_dir_all(&dir).ok();
    outcome
}

type Outcome = Comparison;

impl Outcome {
    /// Every compared cell agreed and no deviation rule was needed.
    fn assert_exact(&self) {
        assert!(self.mismatches.is_empty(), "{:#?}", self.mismatches);
        assert!(self.deviations.is_empty(), "{:#?}", self.deviations);
    }
}

const UNCACHED: WriteOptions = WriteOptions {
    cached_results: false,
};

#[test]
fn gnumeric_recalculates_the_export_to_unicels_values() {
    let Some(ssconvert) = ssconvert() else {
        println!("{NOTICE}");
        return;
    };
    let plans = vec![("fidelity".to_string(), fidelity_workbook().plan())];
    let uncached = check_with_gnumeric(&ssconvert, "gn-fidelity", &plans, UNCACHED);
    assert!(uncached.compared >= 80, "{uncached:?}");
    uncached.assert_exact();
    // The file as a user gets it (with cached results) recalculates the same.
    check_with_gnumeric(
        &ssconvert,
        "gn-fidelity-cached",
        &plans,
        WriteOptions::default(),
    )
    .assert_exact();
}

/// Proof that the comparison exercises the formulas, not the cached
/// results: a deliberately wrong cached value comes back recalculated.
#[test]
fn gnumeric_comparison_is_not_fooled_by_cached_results() {
    let Some(ssconvert) = ssconvert() else {
        println!("{NOTICE}");
        return;
    };
    let dir = scratch_dir("gn-cached");
    let mut plan = fidelity_workbook().plan();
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
    let name = plan.sheets[0].name.clone();
    let sheets = recalculated_sheets(&ssconvert, &xlsx, &[&name]);
    assert_eq!(sheets[0][row][col].parse::<f64>().ok(), Some(1.5));
    std::fs::remove_dir_all(&dir).ok();
}

/// Formulas that read other sheets, recalculated by Gnumeric on every
/// sheet, with and without cached results.
#[test]
fn gnumeric_agrees_on_cross_sheet_formulas() {
    let Some(ssconvert) = ssconvert() else {
        println!("{NOTICE}");
        return;
    };
    let plans = vec![("cross-sheet".to_string(), cross_sheet_workbook().plan())];
    let outcome = check_with_gnumeric(&ssconvert, "gn-cross-sheet", &plans, UNCACHED);
    assert_eq!(outcome.compared, 19, "every exported formula was compared");
    outcome.assert_exact();
    check_with_gnumeric(
        &ssconvert,
        "gn-cross-sheet-cached",
        &plans,
        WriteOptions::default(),
    )
    .assert_exact();
}

#[test]
fn gnumeric_agrees_on_the_example_workbooks() {
    let Some(ssconvert) = ssconvert() else {
        println!("{NOTICE}");
        return;
    };
    let outcome = check_with_gnumeric(&ssconvert, "gn-examples", &example_plans(), UNCACHED);
    assert!(outcome.compared > 0);
    outcome.assert_exact();
}

#[test]
fn gnumeric_agrees_on_dates_and_money() {
    let Some(ssconvert) = ssconvert() else {
        println!("{NOTICE}");
        return;
    };
    let (plan, formulas) = dates_and_money_plan();
    let plans = vec![("dates and money".to_string(), plan)];
    let outcome = check_with_gnumeric(&ssconvert, "gn-dates", &plans, UNCACHED);
    assert_eq!(outcome.compared, formulas);
    outcome.assert_exact();
}

/// Every registered function with deliberately awkward arguments,
/// recalculated by Gnumeric. Apart from the five documented places where
/// Gnumeric does not follow Excel (each counted), every cell must agree.
#[test]
fn gnumeric_agrees_on_every_registered_function() {
    let Some(ssconvert) = ssconvert() else {
        println!("{NOTICE}");
        return;
    };
    let plans = vec![("functions".to_string(), registry_workbook().0.plan())];
    let outcome = check_with_gnumeric(&ssconvert, "gn-functions", &plans, UNCACHED);
    let excused: usize = outcome.deviations.values().sum();
    println!(
        "registered functions: Gnumeric compared {} formula cells, {} differ, \
         {excused} are known Gnumeric deviations from Excel",
        outcome.compared,
        outcome.mismatches.len()
    );
    assert!(outcome.compared > 1000, "{}", outcome.compared);
    assert!(outcome.mismatches.is_empty(), "{:#?}", outcome.mismatches);
    let counts: Vec<usize> = outcome.deviations.values().copied().collect();
    assert_eq!(
        (outcome.deviations.len(), excused),
        (5, 41),
        "the known deviations changed: {:#?} ({counts:?})",
        outcome.deviations
    );
}

/// The self-checking export (the file to open in Excel): its own check
/// sheet, recalculated by Gnumeric, counts no failures beyond Gnumeric's
/// known deviations, and does count a planted wrong value.
#[test]
fn gnumeric_reads_the_self_check_sheet() {
    let Some(ssconvert) = ssconvert() else {
        println!("{NOTICE}");
        return;
    };
    let dir = scratch_dir("gn-check");
    let mut failures = 0;
    let mut checked = 0;
    for (name, plan) in check_plans() {
        let xlsx = dir.join(format!("{name}.xlsx"));
        write_plan_with_check(&plan, &xlsx).unwrap();
        let rows = recalculated_sheets(&ssconvert, &xlsx, &[CHECK_SHEET]).remove(0);
        let (failed, total) = check_sheet_totals(&rows);
        println!("Gnumeric check sheet {name}: {failed} of {total} differ");
        for row in rows
            .iter()
            .filter(|r| r.get(6).is_some_and(|c| c == "FAIL"))
        {
            println!("  FAIL {row:?}");
        }
        assert_eq!(total, checked_formulas(&plan), "{name}");
        if name != "all_functions" {
            assert_eq!(failed, 0, "{name}");
        }
        failures += failed;
        checked += total;
    }
    // Only the known Gnumeric deviations (see the test above).
    assert_eq!(failures, 41);
    assert!(checked > 2000, "{checked}");

    // A wrong expected value is caught.
    let mut plan = fidelity_workbook().plan();
    let e1 = plan.sheets[0]
        .cells
        .iter_mut()
        .find(|c| c.address.to_string() == "E1")
        .unwrap();
    e1.value = ExportValue::Number(999.0);
    let xlsx = dir.join("wrong.xlsx");
    write_plan_with_check(&plan, &xlsx).unwrap();
    let rows = recalculated_sheets(&ssconvert, &xlsx, &[CHECK_SHEET]).remove(0);
    assert_eq!(check_sheet_totals(&rows).0, 1);
    assert_eq!(rows[2][1], "DIFFERENCES FOUND");
    std::fs::remove_dir_all(&dir).ok();
}
