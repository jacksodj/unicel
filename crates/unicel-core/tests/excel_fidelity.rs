//! Fidelity of the Excel export: every exported formula, recalculated the
//! way Excel would (plain numbers, no units), gives the value Unicel shows.
//!
//! The in-repo oracle is `evaluate_excel_formula`, which evaluates the
//! Excel formula text with Unicel's own evaluator over the exported raw
//! values. `tests/excel_libreoffice.rs` checks the same workbook with an
//! independent spreadsheet engine when one is installed.

mod excel_support;

use excel_support::*;
use unicel_core::formats::excel::{ExportValue, Translation};
use unicel_core::formats::WorkbookFile;
use unicel_core::formula::FunctionRegistry;

#[test]
fn every_formula_in_the_fidelity_workbook_is_faithful_or_value_only() {
    let plan = fidelity_workbook().plan();
    let tally = assert_fidelity(&plan);
    println!(
        "fidelity workbook: {} formulas, {} values",
        tally.formulas, tally.values
    );
    assert!(tally.formulas >= 80, "{tally:?}");
}

/// Cases that must stay formulas: the safety net may not hide a translator
/// that gives up on them.
#[test]
fn important_cases_are_exported_as_formulas() {
    let plan = fidelity_workbook().plan();
    let expected = [
        ("D1", "A13+A14"),
        ("D14", "10-(2+3)"),
        ("D15", "12/(2*3)"),
        ("D16", "2^(3^2)"),
        ("D17", "-2^2"),
        ("D8", "A13>A14"),
        ("E1", "A1+A2*cm_to_m_m"),
        ("E3", "A1-A2*cm_to_m_m"),
        ("E4", "A3+A4*in_to_ft_m"),
        ("E5", "A5+A6*eur_to_usd_m"),
        ("E6", "A7+(A8*f_to_c_m+f_to_c_o)"),
        ("E8", "A1>A2*cm_to_m_m"),
        ("E12", "A1>A2*cm_to_m_m"),
        ("E14", "A20+A21*dollar_per_year_to_dollar_per_quarter_m"),
        ("E15", "A1+A15"),
        ("F1", "A9*A10*scale_mb_times_dollar_per_kb_m"),
        ("F2", "A18*A19*scale_tb_times_dollar_per_gb_m"),
        ("F6", "A5*A17"),
        ("G1", "A16&\" x \"&A13"),
        ("G2", "\"Total: \"&(A1&\" m\")"),
        ("H1", "SUM(C1:C3)"),
        ("H2", "AVERAGE(C1:C3)"),
        ("H3", "MIN(C1:C3)"),
        ("H4", "MAX(C1:C3)"),
        ("H9", "SUM(A1,A2*cm_to_m_m)"),
        ("H12", "IF(A1>A2*cm_to_m_m,A13,A14)"),
        ("H13", "IF(A13<A14,A1,A2)"),
        ("H14", "ROUND(A13/3,2)"),
        ("H16", "CEILING(A1,30*cm_to_m_m)"),
        ("H19", "A1*m_to_cm_m"),
        ("H20", "A7*c_to_f_m+c_to_f_o"),
        ("H22", "A11*mi_per_hr_to_km_per_hr_m"),
        ("H23", "A20*dollar_per_quarter_to_dollar_per_year_m"),
        ("I1", "I1*2"),
        ("I2", "Q1+A2*cm_to_m_m"),
        ("I8", "price*2"),
    ];
    for (address, formula) in expected {
        assert_eq!(formula_of(&plan, 0, address), formula, "{address}");
    }
}

#[test]
fn values_are_unicels() {
    let plan = fidelity_workbook().plan();
    // Defect 2: grouping is kept.
    assert_eq!(number(&plan, 0, "D14"), 5.0);
    assert_eq!(number(&plan, 0, "D15"), 2.0);
    assert_eq!(number(&plan, 0, "D16"), 512.0);
    assert_eq!(number(&plan, 0, "D17"), 4.0);
    // Defect 3: compatible units are converted.
    assert_eq!(number(&plan, 0, "E1"), 1.5);
    assert_eq!(number(&plan, 0, "E2"), 150.0);
    assert_eq!(number(&plan, 0, "E6"), 40.0);
    // Defect 4: scales cancel.
    assert_eq!(number(&plan, 0, "F1"), 204_800.0);
    assert_eq!(number(&plan, 0, "F2"), 1_536_000.0);
    // A comparison is a boolean, written as Excel's TRUE.
    assert_eq!(cell(&plan, 0, "D8").value, ExportValue::Boolean(true));
}

#[test]
fn mixed_unit_ranges_are_values_with_a_reason() {
    let plan = fidelity_workbook().plan();
    for address in ["H5", "H6", "H7", "H8"] {
        let c = cell(&plan, 0, address);
        assert_eq!(
            c.value_only_reason(),
            Some("range mixes units"),
            "{address}"
        );
    }
    // The value written is Unicel's: 1 m + 50 cm + 2 m = 3.5 m.
    assert_eq!(number(&plan, 0, "H5"), 3.5);
}

#[test]
fn units_and_warnings_reach_the_metadata() {
    let plan = fidelity_workbook().plan();
    let e1 = cell(&plan, 0, "E1");
    assert_eq!(e1.unit, "m");
    assert_eq!(e1.excel_ref, "I1");
    let e15 = cell(&plan, 0, "E15");
    assert!(
        e15.note().unwrap().contains("Incompatible units"),
        "{e15:?}"
    );
    let a1 = cell(&plan, 0, "A1");
    assert!(a1.translation.is_none());
    assert_eq!(a1.unit, "m");
}

#[test]
fn errors_text_lower_case_and_unknown_names() {
    let plan = fidelity_workbook().plan();
    // An error the formula reproduces stays a formula.
    assert_eq!(formula_of(&plan, 0, "I4"), "1/0");
    assert!(
        matches!(cell(&plan, 0, "I4").value, ExportValue::Error { ref code, .. } if code == "#DIV/0!")
    );
    // Comparing metres with seconds fails in Unicel but not in Excel.
    let i5 = cell(&plan, 0, "I5");
    assert!(i5
        .value_only_reason()
        .unwrap()
        .starts_with("fidelity check failed"));
    // A lower-case reference is a (missing) name in Unicel, not a cell.
    let i6 = cell(&plan, 0, "I6");
    assert!(i6.value_only_reason().unwrap().contains("'b1'"), "{i6:?}");
    assert!(matches!(i6.value, ExportValue::Error { .. }));
    assert!(cell(&plan, 0, "I7")
        .value_only_reason()
        .unwrap()
        .contains("not a known function"));
    // Text concatenation with `+`.
    assert_eq!(formula_of(&plan, 0, "I10"), "A16&1");
    assert_eq!(
        cell(&plan, 0, "G2").value,
        ExportValue::Text("Total: 1 m".to_string())
    );
}

#[test]
fn named_ranges_are_defined_names_and_lookalikes_are_not() {
    let mut b = Book::new();
    b.num("A1", 0.2, "")
        .name("tax_rate", "A1")
        .num("B1", 100.0, "USD")
        .name("b2", "B1")
        .formula("C1", "=B1*tax_rate")
        .formula("C2", "=b2*2");
    let plan = b.plan();
    assert_fidelity(&plan);
    assert_eq!(formula_of(&plan, 0, "C1"), "C1*tax_rate");
    let name = &plan.defined_names[0];
    assert_eq!(name.name, "tax_rate");
    assert_eq!(name.refers_to, "='Sheet1'!$A$1");
    assert_eq!(plan.defined_names.len(), 1);
    assert_eq!(plan.skipped_names[0].0, "b2");
    assert!(cell(&plan, 0, "C2").value_only_reason().is_some());
    assert_eq!(number(&plan, 0, "C2"), 200.0);
}

#[test]
fn conversion_names_avoid_workbook_names() {
    let mut b = Book::new();
    b.num("A1", 1.0, "m")
        .num("A2", 50.0, "cm")
        .name("cm_to_m", "A1")
        .formula("A3", "=A1+A2");
    let plan = b.plan();
    assert_fidelity(&plan);
    assert_eq!(formula_of(&plan, 0, "A3"), "A1+A2*cm_to_m_2_m");
}

#[test]
fn several_sheets() {
    let mut b = Book::new();
    b.num("A1", 2.0, "km").formula("A2", "=A1+500m");
    b.add_sheet("Second sheet");
    b.num("A1", 3.0, "ft").formula("B1", "=A1+6in");
    let plan = b.plan();
    assert_fidelity(&plan);
    assert_eq!(formula_of(&plan, 0, "A2"), "A1+500*m_to_km_m");
    assert_eq!(formula_of(&plan, 1, "B1"), "A1+6*in_to_ft_m");
    assert_eq!(number(&plan, 1, "B1"), 3.5);
}

/// References to other sheets are written in Excel's syntax, on the
/// doubled column layout of the target sheet, with Excel's quoting, and
/// recalculate to Unicel's values (unit conversions included).
#[test]
fn cross_sheet_formulas_are_faithful_and_written_as_excel_writes_them() {
    let plan = cross_sheet_workbook().plan();
    let tally = assert_fidelity(&plan);
    println!(
        "cross-sheet workbook: {} formulas, {} values",
        tally.formulas, tally.values
    );

    for (address, excel, value) in [
        ("B1", "'Raw Data'!A1+A1*m_to_cm_m", 250.0),
        ("B2", "A1+'Raw Data'!A1*cm_to_m_m", 2.5),
        ("B3", "SUM('Raw Data'!C1:C3)", 6.5),
        // The name as the workbook spells it, whatever case was typed.
        ("B4", "AVERAGE('Raw Data'!C1:C3)*A2", 6.5),
        ("B5", "'Q1'!A1*2", 2.0),
        ("B6", "SUMIF('Raw Data'!E1:E3,\"x\",'Raw Data'!C1:C3)", 4.5),
        (
            "B7",
            "INDEX('Raw Data'!C1:C3,MATCH(\"y\",'Raw Data'!E1:E3,0))",
            2.0,
        ),
        ("B8", "'Raw Data'!A1*cm_to_ft_m", 0.5 / 0.3048),
        ("B11", "total*2", 7.0),
        ("B12", "SUM('Raw Data'!C1:C3)+SUM(E1:E2)", 9.0),
        ("B15", "MAX('Raw Data'!C1:C3,'Q1'!A1)", 3.5),
        ("B16", "'Q1'!A3/2", 6.25),
        ("B18", "'Raw Data'!G1+'Raw Data'!G2", 9.5),
    ] {
        assert_eq!(formula_of(&plan, 0, address), excel, "{address}");
        assert!(close(number(&plan, 0, address), value), "{address}");
    }
    assert_eq!(formula_of(&plan, 0, "B10"), "'Raw Data'!A3&\" each\"");
    assert_eq!(
        formula_of(&plan, 0, "B13"),
        "'Q1'!A1>'Raw Data'!A1*cm_to_m_m"
    );
    assert_eq!(
        formula_of(&plan, 0, "B14"),
        "'Raw Data'!C2*'Q1'!A2*scale_m_times_dollar_per_ft_m"
    );
    assert_eq!(formula_of(&plan, 1, "D1"), "Main!A1*3");
    assert_eq!(formula_of(&plan, 1, "D2"), "SUM(Main!E1:E2)+C1");
    assert_eq!(formula_of(&plan, 2, "A3"), "Main!C3+'Raw Data'!G1");
    // A reference to a sheet that does not exist is a value, with a reason;
    // so is one to a sheet whose name has an apostrophe (Excel writes
    // `'Bob''s'!A1`, which Gnumeric cannot read).
    let missing = cell(&plan, 0, "B17");
    assert!(
        missing.value_only_reason().unwrap().contains("Missing"),
        "{:?}",
        missing.translation
    );
    let apostrophe = cell(&plan, 0, "B9");
    assert!(
        apostrophe
            .value_only_reason()
            .unwrap()
            .contains("apostrophe"),
        "{:?}",
        apostrophe.translation
    );
    assert_eq!(number(&plan, 0, "B9"), 10.0);
    assert_eq!((tally.formulas, tally.values), (19, 2));
}

#[test]
fn uncalculated_formulas_are_not_claimed_faithful() {
    let mut workbook = unicel_core::workbook::Workbook::new("Raw");
    workbook
        .active_sheet_mut()
        .set(
            unicel_core::table::CellAddr::new("A", 1),
            unicel_core::cell::Cell::with_formula("=1+1"),
        )
        .unwrap();
    let plan = unicel_core::formats::excel::plan_export(&workbook);
    let c = cell(&plan, 0, "A1");
    assert!(c.value_only_reason().unwrap().contains("no value"), "{c:?}");
}

/// Every registered function, called with a handful of generic argument
/// shapes. Whatever each function's `excel` annotation, each cell must be
/// faithful or value-only.
#[test]
fn every_registered_function_is_faithful_or_value_only() {
    let (mut b, cells) = registry_workbook();
    let registry = FunctionRegistry::standard();
    let plan = b.plan();
    let tally = assert_fidelity(&plan);

    let mut per_function: std::collections::BTreeMap<&str, (usize, usize)> = Default::default();
    for (address, name) in &cells {
        let entry = per_function.entry(name).or_default();
        match cell(&plan, 0, address).translation.as_ref().unwrap() {
            Translation::Formula(_) => entry.0 += 1,
            Translation::ValueOnly { .. } => entry.1 += 1,
        }
    }
    println!(
        "{} functions, {} calls: {} exported as formulas, {} as values",
        registry.len(),
        cells.len(),
        tally.formulas,
        tally.values
    );
    let never: Vec<&str> = per_function
        .iter()
        .filter(|(_, (f, _))| *f == 0)
        .map(|(n, _)| *n)
        .collect();
    println!("never exported as a formula: {never:?}");
}

/// The example workbooks: report how much is exported as formulas.
#[test]
fn example_workbooks_export_mostly_as_formulas() {
    // The repository's example workbooks (the files the app bundles).
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "usheet"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let (mut formulas, mut values) = (0, 0);
    for path in paths {
        let mut workbook = WorkbookFile::load_from_file(&path)
            .unwrap()
            .to_workbook()
            .unwrap();
        recalculate(&mut workbook);
        let plan = unicel_core::formats::excel::plan_export(&workbook);
        let tally = assert_fidelity(&plan);
        println!(
            "{}: {} formulas, {} values",
            path.file_name().unwrap().to_string_lossy(),
            tally.formulas,
            tally.values
        );
        for (_, c) in plan.formula_cells() {
            if let Some(reason) = c.value_only_reason() {
                println!("  value only {} {:?}: {reason}", c.address, c.formula);
            }
        }
        formulas += tally.formulas;
        values += tally.values;
    }
    let ratio = formulas as f64 / (formulas + values) as f64;
    println!(
        "examples: {formulas} formulas, {values} values ({:.0}% formulas)",
        ratio * 100.0
    );
    assert!(
        ratio >= 0.9,
        "only {:.0}% exported as formulas",
        ratio * 100.0
    );
}

/// Excel refuses to load a formula it cannot accept (too few or too many
/// arguments, an unknown function) and offers to "repair" the workbook.
/// Every formula of every test workbook is inside Excel's limits, the
/// limits table knows every function the export writes, and the calls
/// Unicel accepts but Excel does not are exported as values.
#[test]
fn every_exported_formula_is_one_excel_accepts() {
    use unicel_core::formats::excel::Translation;
    let mut formulas = 0;
    for (name, plan) in check_plans() {
        for cell in plan.sheets.iter().flat_map(|s| &s.cells) {
            match &cell.translation {
                Some(Translation::ValueOnly { reason }) => assert!(
                    !reason.contains("not a function Excel is known to accept"),
                    "{name} {}: {:?}: {reason}",
                    cell.address,
                    cell.formula
                ),
                Some(Translation::Formula(_)) => formulas += 1,
                None => {}
            }
        }
    }
    assert!(formulas > 2000, "{formulas}");

    let mut book = Book::new();
    book.num("A1", 2.0, "")
        .formula("B1", "=SUM()")
        .formula("B2", "=COUNT()")
        .formula("B3", "=COUNTA()")
        .formula("B4", "=SUM(A1)");
    let plan = book.plan();
    for address in ["B1", "B2", "B3"] {
        let cell = cell(&plan, 0, address);
        assert!(cell.excel_formula().is_none(), "{address} is a formula");
        assert!(
            cell.note()
                .is_some_and(|n| n.contains("Excel does not accept")),
            "{address}: {:?}",
            cell.note()
        );
    }
    assert_eq!(formula_of(&plan, 0, "B4"), "SUM(A1)");
}

/// Found by opening an export in Microsoft Excel: `TEXT` with something
/// that is not a format code (`TEXT(3, 2.5)` is "23.5" in Excel and "2.5"
/// elsewhere) is exported as its value; real format codes stay formulas.
#[test]
fn text_is_a_formula_only_with_a_real_format_code() {
    let mut book = Book::new();
    book.num("A1", 3.0, "")
        .num("A2", 2.5, "")
        .num("A3", 45322.0, "")
        .formula("B1", "=TEXT(A1, A2)")
        .formula("B2", "=TEXT(A1, \"2.5\")")
        .formula("B3", "=TEXT(A1, \"abc\")")
        .formula("B4", "=TEXT(A1, \"0.00\")")
        .formula("B5", "=TEXT(A2, \"#,##0.0\")")
        .formula("B6", "=TEXT(A3, \"yyyy-mm-dd\")")
        .formula("B7", "=TEXT(A2, \"0%\")");
    let plan = book.plan();
    for address in ["B1", "B2", "B3"] {
        assert!(
            cell(&plan, 0, address).excel_formula().is_none(),
            "{address} is a formula"
        );
    }
    for address in ["B4", "B5", "B6", "B7"] {
        formula_of(&plan, 0, address);
    }
    assert_fidelity(&plan);
}

/// Where another application is known to compute an exported formula
/// differently from Excel, the cell stays a formula and carries a note
/// saying so (owner decision D53).
#[test]
fn known_compatibility_differences_are_noted_on_the_cell() {
    let mut book = Book::new();
    book.num("A1", 2.5, "")
        .num("A2", 3.0, "")
        .num("A3", 7.0, "")
        .formula("B1", "=FACT(A1)")
        .formula("B2", "=MAXIFS(A1:A3, A1:A3, \">100\")")
        .formula("B3", "=INDEX(A2, 1)")
        .formula("B4", "=FACT(A2)")
        .formula("B5", "=MAXIFS(A1:A3, A1:A3, \">2\")")
        .formula("B6", "=SUM(A1:A3)");
    let plan = book.plan();
    for address in ["B1", "B2", "B3"] {
        let cell = cell(&plan, 0, address);
        assert!(cell.excel_formula().is_some(), "{address} is not a formula");
        let note = cell.note().unwrap_or_default();
        assert!(
            note.contains("Compatibility: Gnumeric"),
            "{address}: {note}"
        );
    }
    for address in ["B4", "B5", "B6"] {
        assert_eq!(cell(&plan, 0, address).compatibility, None, "{address}");
    }
}

/// A workbook whose currency rates a user set (EUR at 0.5 per US dollar,
/// GBP at the library's rate): every formula outside a mixed range is exported as a
/// formula, the export recalculates to Unicel's values, and the factors on the
/// Conversions sheet are the workbook's rates, not the library's.
#[test]
fn currency_formulas_export_at_the_workbooks_rates() {
    let plan = user_rates_workbook().plan();
    let tally = assert_fidelity(&plan);
    // A range that mixes currencies is written as its value, as any range
    // of mixed units is (the export does not convert inside a range).
    for (sheet, address) in [(0, "B4"), (0, "B5"), (0, "B6"), (1, "A2")] {
        let reason = cell(&plan, sheet, address).translation.clone();
        assert_eq!(
            reason.as_ref().and_then(|t| t.value_only_reason()),
            Some("range mixes units"),
            "{address}"
        );
    }
    assert_eq!((tally.formulas, tally.values), (11, 4), "{tally:?}");
    for row in [1, 2, 3, 7, 8, 9, 10, 11, 12, 13] {
        formula_of(&plan, 0, &format!("B{row}"));
    }
    formula_of(&plan, 1, "A1");

    // Unicel's values are at the workbook's rate: 60 EUR is 120 USD.
    assert!(close(number(&plan, 0, "B1"), 220.0));
    assert!(close(number(&plan, 0, "B8"), 50.0));
    assert!(close(number(&plan, 0, "B13"), 10.0 * 1.27 * 0.5));

    let factor = |from: &str, to: &str| {
        plan.conversions
            .iter()
            .find(|entry| entry.from_unit == from && entry.to_unit == to)
            .unwrap_or_else(|| {
                panic!(
                    "no factor {from} -> {to} in {:#?}",
                    plan.conversions
                        .iter()
                        .map(|e| (&e.from_unit, &e.to_unit, e.multiplier))
                        .collect::<Vec<_>>()
                )
            })
            .multiplier
    };
    assert!(close(factor("EUR", "USD"), 2.0));
    assert!(close(factor("USD", "EUR"), 0.5));
    assert!(close(factor("GBP", "EUR"), 1.27 * 0.5));
}
