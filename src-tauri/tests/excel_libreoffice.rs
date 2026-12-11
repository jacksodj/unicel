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
use unicel_lib::formats::excel::{write_plan, ExportPlan, ExportValue, WriteOptions};

const CSV_FILTER: &str =
    "csv:Text - txt - csv (StarCalc):44,34,76,1,,0,false,true,false,false,false,-1";

fn soffice() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("soffice"))
        .find(|candidate| candidate.is_file())
}

/// A fresh directory for one run (LibreOffice profiles must not be shared
/// between concurrent runs).
fn scratch_dir(label: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("unicel-lo-{label}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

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

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', true) => quoted = false,
            ('"', false) if field.is_empty() => quoted = true,
            (',', false) => row.push(std::mem::take(&mut field)),
            ('\n', false) => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            ('\r', false) => {}
            (c, _) => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// A number as LibreOffice writes it, with the resolution it was written
/// at. LibreOffice formats the results of date and time functions as dates
/// and times (Excel does not when it loads a file); those are read back as
/// serial numbers (days since 1899-12-30) to the second.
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
    if let Ok(date) = chrono::NaiveDate::parse_from_str(text, "%m/%d/%Y") {
        return Some(((date - epoch).num_days() as f64, 0.0));
    }
    if let Some((date, clock)) = text.split_once(' ') {
        if let Ok(date) = chrono::NaiveDate::parse_from_str(date, "%m/%d/%Y") {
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
        let got = rows
            .get(c.excel_row as usize)
            .and_then(|r| r.get(c.excel_col as usize))
            .cloned()
            .unwrap_or_default();
        let ok = match &c.value {
            ExportValue::Number(n) => lo_number(&got)
                .is_some_and(|(g, tolerance)| close(*n, g) || (n - g).abs() <= tolerance),
            ExportValue::Text(t) => &got == t,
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

/// Load, recalculate and plan the example workbooks.
fn example_plans() -> Vec<(String, ExportPlan)> {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples");
    let mut paths: Vec<_> = std::fs::read_dir(&examples)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "usheet"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let mut workbook = unicel_lib::formats::WorkbookFile::load_from_file(&path)
                .unwrap()
                .to_workbook()
                .unwrap();
            recalculate(&mut workbook);
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            (name, unicel_lib::formats::excel::plan_export(&workbook))
        })
        .collect()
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

/// Differences between LibreOffice and Unicel that are understood and are
/// not export defects. Anything else fails the test.
const KNOWN_LIBREOFFICE_DIFFERENCES: &[(&str, &str)] = &[
    ("RAND", "volatile: every evaluation is a new random number"),
    (
        "RANDBETWEEN",
        "volatile: every evaluation is a new random number",
    ),
    (
        "XLOOKUP",
        "LibreOffice 24.2 has no XLOOKUP and shows #NAME?; Excel has it",
    ),
    (
        "DATE",
        "LibreOffice reads a year below 100 as 19xx/20xx; Excel and Unicel add it to 1900",
    ),
    (
        "DAY",
        "serials below 61: LibreOffice counts real days from 1899-12-30; Excel and Unicel include the fictitious 1900-02-29",
    ),
    (
        "EDATE",
        "serials below 61: LibreOffice counts real days from 1899-12-30; Excel and Unicel include the fictitious 1900-02-29",
    ),
    (
        "TIME",
        "Excel and Unicel truncate fractional parts; LibreOffice carries them over",
    ),
    (
        "MODE",
        "with several modes Excel and Unicel return the first met; LibreOffice differs",
    ),
    (
        "PPMT",
        "results around 1e-9 at an absurd interest rate differ by rounding noise",
    ),
];

/// Every registered function with generic arguments, recalculated by
/// LibreOffice. A difference must be one of the understood ones above.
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
    assert!(compared > 0);
    let unexplained: Vec<&String> = mismatches
        .iter()
        .filter(|m| {
            !KNOWN_LIBREOFFICE_DIFFERENCES
                .iter()
                .any(|(name, _)| m.contains(&format!("Some(\"={name}(")))
        })
        .collect();
    assert!(unexplained.is_empty(), "{unexplained:#?}");
}

/// Date and money functions with realistic arguments, where LibreOffice
/// and Excel agree: every one must be exported as a formula and
/// recalculate to Unicel's value. (The all-functions test above feeds
/// dates such as serial 3, where LibreOffice and Excel differ.)
#[test]
fn libreoffice_agrees_on_dates_and_money() {
    let Some(soffice) = soffice() else {
        println!("NOTICE: soffice is not on PATH; skipping the LibreOffice check");
        return;
    };
    let mut book = Book::new();
    book.num("A1", 45322.0, "") // 2024-01-31
        .num("A2", 43845.0, "") // 2020-01-15
        .num("B1", -70000.0, "")
        .num("B2", 12000.0, "")
        .num("B3", 15000.0, "")
        .num("B4", 18000.0, "")
        .num("B5", 21000.0, "")
        .num("B6", 26000.0, "");
    let formulas = [
        "=YEAR(DATE(2024, 1, 31))",
        "=MONTH(A1)",
        "=DAY(A1)",
        "=DAY(EDATE(A1, 1))",
        "=MONTH(EDATE(A1, 13))",
        "=EOMONTH(DATE(2024, 2, 10), 0) - DATE(2024, 2, 1)",
        "=WEEKDAY(DATE(2024, 1, 1))",
        "=WEEKDAY(A1, 2)",
        "=DAYS(DATE(2024, 3, 1), DATE(2024, 2, 1))",
        "=DATEDIF(A2, A1, \"Y\")",
        "=DATEDIF(A2, A1, \"M\")",
        "=DATEDIF(A2, A1, \"D\")",
        "=HOUR(0.75)",
        "=MINUTE(TIME(3, 45, 10))",
        "=SECOND(TIME(3, 45, 10))",
        "=YEAR(A1 + 366)",
        "=PMT(0.05 / 12, 60, 20000)",
        "=PV(0.08 / 12, 240, 500)",
        "=FV(0.06 / 12, 10, -200, -500, 1)",
        "=NPV(0.1, B1:B6)",
        "=IRR(B1:B6)",
        "=RATE(48, -200, 8000)",
        "=NPER(0.01, -100, -1000, 10000, 1)",
        "=IPMT(0.1 / 12, 1, 36, 8000)",
        "=PPMT(0.1 / 12, 1, 24, 2000)",
        "=SLN(30000, 7500, 10)",
    ];
    for (row, formula) in formulas.iter().enumerate() {
        book.formula(&format!("D{}", row + 1), formula);
    }
    let plan = book.plan();
    for row in 1..=formulas.len() {
        // Fails, naming the reason, if a cell was exported as a value.
        formula_of(&plan, 0, &format!("D{row}"));
    }
    assert_fidelity(&plan);

    let plans = vec![("dates and money".to_string(), plan)];
    let (compared, mismatches) = check_with_libreoffice(&soffice, "dates", &plans);
    assert_eq!(compared, formulas.len());
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}
