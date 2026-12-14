//! Helpers shared by the Excel export tests: building workbooks, and the
//! fidelity invariant every exported formula must satisfy.
#![allow(dead_code)]

use std::path::PathBuf;
use unicel_core::cell::Cell;
use unicel_core::formats::excel::{
    evaluate_excel_formula, plan_export, ExportPlan, ExportValue, PlainError, PlannedCell,
    Translation,
};
use unicel_core::formula::{Arity, FunctionRegistry};
use unicel_core::table::CellAddr;
use unicel_core::units::{parse_unit, BaseDimension, Unit, UnitLibrary};
use unicel_core::workbook::Workbook;

/// A unit parsed the way cell input parses it.
pub fn unit(symbol: &str) -> Unit {
    if symbol.is_empty() {
        return Unit::dimensionless();
    }
    if symbol == "%" {
        // What PERCENT and `25%` produce.
        return Unit::simple("%", BaseDimension::Custom("%".to_string()));
    }
    let library = UnitLibrary::new();
    parse_unit(symbol, &library).unwrap_or_else(|e| panic!("unit {symbol}: {e}"))
}

/// A workbook under construction.
pub struct Book {
    pub workbook: Workbook,
    sheet: usize,
}

impl Default for Book {
    fn default() -> Self {
        Self::new()
    }
}

impl Book {
    pub fn new() -> Self {
        Self {
            workbook: Workbook::new("Fidelity"),
            sheet: 0,
        }
    }

    /// Continue on a new sheet.
    pub fn add_sheet(&mut self, name: &str) -> &mut Self {
        self.sheet = self.workbook.add_sheet_with_name(name).unwrap();
        self
    }

    fn set(&mut self, address: &str, cell: Cell) -> &mut Self {
        let addr = CellAddr::parse(address).unwrap();
        self.workbook
            .get_sheet_mut(self.sheet)
            .unwrap()
            .set(addr, cell)
            .unwrap_or_else(|e| panic!("{address}: {e}"));
        self
    }

    pub fn num(&mut self, address: &str, value: f64, unit_symbol: &str) -> &mut Self {
        self.set(address, Cell::new(value, unit(unit_symbol)))
    }

    pub fn text(&mut self, address: &str, text: &str) -> &mut Self {
        self.set(address, Cell::with_text(text))
    }

    pub fn boolean(&mut self, address: &str, value: bool) -> &mut Self {
        self.set(address, Cell::with_boolean(value))
    }

    pub fn formula(&mut self, address: &str, formula: &str) -> &mut Self {
        self.set(address, Cell::with_formula(formula))
    }

    pub fn name(&mut self, name: &str, address: &str) -> &mut Self {
        self.workbook
            .set_named_range(name, self.sheet, CellAddr::parse(address).unwrap())
            .unwrap();
        self
    }

    /// Recalculate every formula, then plan the export.
    pub fn plan(&mut self) -> ExportPlan {
        recalculate(&mut self.workbook);
        plan_export(&self.workbook)
    }
}

/// Recalculate every formula of every sheet, with the workbook's names,
/// in dependency order across sheets.
pub fn recalculate(workbook: &mut Workbook) {
    workbook.recalculate_all().unwrap();
}

/// A planned cell by sheet index and Unicel address.
pub fn cell<'p>(plan: &'p ExportPlan, sheet: usize, address: &str) -> &'p PlannedCell {
    plan.sheets[sheet]
        .cell(address)
        .unwrap_or_else(|| panic!("no planned cell {address}"))
}

/// The Excel formula of a cell, failing with the value-only reason.
pub fn formula_of(plan: &ExportPlan, sheet: usize, address: &str) -> String {
    let c = cell(plan, sheet, address);
    match &c.translation {
        Some(Translation::Formula(f)) => f.clone(),
        Some(Translation::ValueOnly { reason }) => {
            panic!(
                "{address} ({:?}) was exported as a value: {reason}",
                c.formula
            )
        }
        None => panic!("{address} is not a formula cell"),
    }
}

/// Unicel's number in a cell.
pub fn number(plan: &ExportPlan, sheet: usize, address: &str) -> f64 {
    match &cell(plan, sheet, address).value {
        ExportValue::Number(n) => *n,
        other => panic!("{address} holds {other:?}"),
    }
}

/// Counts of formula cells exported as formulas and as values.
#[derive(Debug, Default, Clone, Copy)]
pub struct Tally {
    pub formulas: usize,
    pub values: usize,
}

/// The invariant, for every formula cell of a plan: it is exported as a
/// value with a reason, or its Excel formula, evaluated with plain numbers
/// over the plan, gives Unicel's value.
pub fn assert_fidelity(plan: &ExportPlan) -> Tally {
    let mut tally = Tally::default();
    for (sheet, c) in plan.formula_cells() {
        match c.translation.as_ref().unwrap() {
            Translation::ValueOnly { reason } => {
                assert!(!reason.is_empty(), "{} has no reason", c.address);
                tally.values += 1;
            }
            // A clock or random-number formula has no fixed value to match.
            Translation::Formula(_) if c.is_volatile() => tally.formulas += 1,
            Translation::Formula(f) => {
                let outcome = evaluate_excel_formula(plan, sheet, f);
                assert!(
                    agrees(&c.value, &outcome),
                    "sheet {sheet} {} {:?} -> ={f}: Unicel {:?}, Excel {:?}",
                    c.address,
                    c.formula,
                    c.value,
                    outcome
                );
                tally.formulas += 1;
            }
        }
    }
    tally
}

/// Relative 1e-9 / absolute 1e-12 numeric agreement.
pub fn close(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-12 || (a - b).abs() <= 1e-9 * a.abs().max(b.abs())
}

fn agrees(
    expected: &ExportValue,
    outcome: &Result<unicel_core::formula::EvalResult, PlainError>,
) -> bool {
    match (expected, outcome) {
        (ExportValue::Number(a), Ok(r)) => r.as_number().is_some_and(|b| close(*a, b)),
        (ExportValue::Text(a), Ok(r)) => r.as_text() == Some(a.as_str()),
        (ExportValue::Boolean(a), Ok(r)) => r.as_bool() == Some(*a),
        (ExportValue::Error { .. }, Err(PlainError::Eval(_))) => true,
        _ => false,
    }
}

/// A workbook exercising every kind of formula the exporter handles. The
/// LibreOffice test recalculates its export independently.
pub fn fidelity_workbook() -> Book {
    let mut b = Book::new();
    // Inputs.
    b.num("A1", 1.0, "m")
        .num("A2", 50.0, "cm")
        .num("A3", 2.0, "ft")
        .num("A4", 6.0, "in")
        .num("A5", 100.0, "USD")
        .num("A6", 50.0, "EUR")
        .num("A7", 20.0, "C")
        .num("A8", 68.0, "F")
        .num("A9", 100.0, "MB")
        .num("A10", 2.0, "$/KB")
        .num("A11", 60.0, "mi/hr")
        .num("A12", 3.0, "hr")
        .num("A13", 10.0, "")
        .num("A14", 4.0, "")
        .num("A15", 5.0, "s")
        .text("A16", "Widgets")
        .num("A17", 0.25, "%")
        .num("A18", 100.0, "TB")
        .num("A19", 15.0, "$/GB")
        .num("A20", 300.0, "$/quarter")
        .num("A21", 1200.0, "$/year");
    // Uniform and mixed ranges.
    b.num("B1", 3.0, "m")
        .num("B2", 4.0, "m")
        .num("B3", 5.5, "m")
        .num("C1", 1.0, "m")
        .num("C2", 50.0, "cm")
        .num("C3", 2.0, "m");

    // Operators with plain numbers.
    b.formula("D1", "=A13+A14")
        .formula("D2", "=A13-A14")
        .formula("D3", "=A13*A14")
        .formula("D4", "=A13/A14")
        .formula("D5", "=A13^2")
        .formula("D6", "=-A13")
        .formula("D7", "=A13&A14")
        .formula("D8", "=A13>A14")
        .formula("D9", "=A13<A14")
        .formula("D10", "=A13>=A14")
        .formula("D11", "=A13<=A14")
        .formula("D12", "=A13=A14")
        .formula("D13", "=A13<>A14")
        .formula("D14", "=10-(2+3)")
        .formula("D15", "=12/(2*3)")
        .formula("D16", "=2^(3^2)")
        .formula("D17", "=-2^2")
        .formula("D18", "=A13-(A14-1)*2")
        .formula("D19", "=(A13+A14)/(A13-A14)")
        .formula("D20", "=A13*50%");

    // Mixed compatible units: the engine converts the right operand.
    b.formula("E1", "=A1+A2")
        .formula("E2", "=A2+A1")
        .formula("E3", "=A1-A2")
        .formula("E4", "=A3+A4")
        .formula("E5", "=A5+A6")
        .formula("E6", "=A7+A8")
        .formula("E7", "=A8-A7")
        .formula("E8", "=A1>A2")
        .formula("E9", "=A2<A1")
        .formula("E10", "=A1=100cm")
        .formula("E11", "=A1+A2-(A2+A1)")
        .formula("E12", "=GT(A1, A2)")
        .formula("E13", "=1m+50cm")
        .formula("E14", "=A20+A21")
        .formula("E15", "=A1+A15") // incompatible: raw numbers, warning
        .formula("E16", "=A1+5"); // a unit and a plain number: raw

    // Products: units combine, scales cancel.
    b.formula("F1", "=A9*A10")
        .formula("F2", "=A18*A19")
        .formula("F3", "=A11*A12")
        .formula("F4", "=A1*A2")
        .formula("F5", "=A1/A2")
        .formula("F6", "=A5*A17")
        .formula("F7", "=A17*A1")
        .formula("F8", "=(A1+A2)^2")
        .formula("F9", "=A1^2")
        .formula("F10", "=A9*A10/A14")
        .formula("F11", "=PERCENT(A13/A14)");

    // Text.
    b.formula("G1", "=A16&\" x \"&A13")
        .formula("G2", "=\"Total: \"+A1")
        .formula("G3", "=A1&\"\"")
        .formula("G4", "=\"Count: \"+A13")
        .formula("G5", "=\"a\"=\"A\"")
        .formula("G6", "=A16")
        .formula("G7", "=\"say \"\"hi\"\"\"");

    // Functions.
    b.formula("H1", "=SUM(B1:B3)")
        .formula("H2", "=AVERAGE(B1:B3)")
        .formula("H3", "=MIN(B1:B3)")
        .formula("H4", "=MAX(B1:B3)")
        .formula("H5", "=SUM(C1:C3)")
        .formula("H6", "=AVERAGE(C1:C3)")
        .formula("H7", "=MIN(C1:C3)")
        .formula("H8", "=MAX(C1:C3)")
        .formula("H9", "=SUM(A1, A2)")
        .formula("H10", "=MAX(A1, A2)")
        .formula("H11", "=MIN(A2, A1, 200cm)")
        .formula("H12", "=IF(A1>A2, A13, A14)")
        .formula("H13", "=IF(A13<A14, A1, A2)")
        .formula("H14", "=ROUND(A13/3, 2)")
        .formula("H15", "=ROUND(A13/3)")
        .formula("H16", "=CEILING(A1, 30cm)")
        .formula("H17", "=CEIL(2.1)")
        .formula("H18", "=FLOOR(2.9)")
        .formula("H19", "=CONVERT(A1, 1cm)")
        .formula("H20", "=CONVERT(A7, 1F)")
        .formula("H21", "=CONVERT(A8, 1C)")
        .formula("H22", "=CONVERT(A11, 1km/hr)")
        .formula("H23", "=CONVERT(A20, 1$/year)")
        .formula("H24", "=AND(A13>A14, A1>A2)")
        .formula("H25", "=NOT(A13>A14)")
        .formula("H26", "=ABS(-A1)")
        .formula("H27", "=SQRT(A14)")
        .formula("H28", "=COUNT(B1:B3)")
        .formula("H29", "=SUM(B1:B3)+SUM(C1:C3)")
        .formula("H30", "=MOD(A13, A14)")
        .formula("H31", "=MEDIAN(B1:B3)")
        .formula("H32", "=POWER(A14, 3)");

    // Formulas of formulas, errors, references.
    b.formula("I1", "=E1*2")
        .formula("I2", "=I1+A2")
        .formula("I3", "=H1/A2")
        .formula("I4", "=1/0")
        .formula("I5", "=A1>A15") // comparing different dimensions: an error
        .formula("I6", "=b1") // lower case: a named reference, not a cell
        .formula("I7", "=NO_SUCH_FUNCTION(1)")
        .formula("I8", "=price*2")
        .formula("I9", "=price+A5")
        .formula("I10", "=A16+1")
        .formula("I11", "=I4+1");
    b.num("J1", 9.5, "USD").name("price", "J1");
    b
}

/// Formulas that read other sheets: values, unit conversions, ranges,
/// lookups, text, names, sheets later in the workbook and earlier ones,
/// and sheet names Excel must quote (`'Raw Data'`, `'Q1'`; `Bob's` is
/// exported as values, see the translator).
/// Sheet 0 is `Main`.
pub fn cross_sheet_workbook() -> Book {
    let mut b = Book::new();
    b.workbook.rename_sheet(0, "Main").unwrap();
    b.num("A1", 2.0, "m")
        .num("A2", 3.0, "")
        .num("C1", 1.0, "m")
        .num("C2", 1.5, "m");
    b.formula("B1", "='Raw Data'!A1 + A1") // 50 cm + 2 m, in cm
        .formula("B2", "=A1 + 'Raw Data'!A1") // in m
        .formula("B3", "=SUM('Raw Data'!B1:B3)")
        .formula("B4", "=AVERAGE('raw data'!B1:B3) * A2")
        .formula("B5", "='Q1'!A1 * 2")
        .formula("B6", "=SUMIF('Raw Data'!C1:C3, \"x\", 'Raw Data'!B1:B3)")
        .formula(
            "B7",
            "=INDEX('Raw Data'!B1:B3, MATCH(\"y\", 'Raw Data'!C1:C3, 0))",
        )
        .formula("B8", "=CONVERT('Raw Data'!A1, 1ft)")
        .formula("B9", "='Bob''s'!A1 * 2")
        .formula("B10", "='Raw Data'!A3 & \" each\"")
        .formula("B11", "=total * 2")
        .formula("B12", "=SUM('Raw Data'!B1:B3) + SUM(C1:C2)")
        .formula("B13", "=Q1!A1 > 'Raw Data'!A1")
        .formula("B14", "='Raw Data'!B2 * Q1!A2")
        .formula("B15", "=MAX('Raw Data'!B1:B3, Q1!A1)")
        .formula("B16", "=Q1!A3 / 2")
        .formula("B17", "=Missing!A1 + 1")
        .formula("B18", "='Raw Data'!D1 + 'Raw Data'!D2");
    b.add_sheet("Raw Data");
    b.num("A1", 50.0, "cm")
        .text("A3", "Widget")
        .num("B1", 1.0, "m")
        .num("B2", 2.0, "m")
        .num("B3", 3.5, "m")
        .text("C1", "x")
        .text("C2", "y")
        .text("C3", "x")
        .formula("D1", "=Main!A1 * 3")
        .formula("D2", "=SUM(Main!C1:C2) + B1")
        .name("total", "B3");
    b.add_sheet("Q1");
    b.num("A1", 1.0, "m")
        .num("A2", 2.0, "$/ft")
        .formula("A3", "=Main!B3 + 'Raw Data'!D1");
    b.add_sheet("Bob's");
    b.num("A1", 5.0, "USD");
    b
}

/// Currency arithmetic in a workbook whose rates a user set: EUR at 0.5
/// per US dollar, and GBP without a rate (so at the library's 1.27 USD).
/// Every formula converts between currencies; the export must apply the
/// workbook's rates, not the library's. Sheet 0 is `Sheet1`, sheet 1
/// `Other`.
pub fn user_rates_workbook() -> Book {
    let mut b = Book::new();
    let mut preferences = b.workbook.unit_preferences().clone();
    preferences.currency_rates.insert("EUR".to_string(), 0.5);
    preferences.currency_rates.remove("GBP");
    b.workbook.set_unit_preferences(preferences).unwrap();
    b.num("A1", 100.0, "USD")
        .num("A2", 60.0, "EUR")
        .num("A3", 10.0, "GBP")
        .num("A4", 2.0, "USD/hr")
        .num("A5", 3.0, "EUR/hr");
    b.formula("B1", "=A1 + A2")
        .formula("B2", "=A2 + A1")
        .formula("B3", "=A2 - A3")
        .formula("B4", "=SUM(A1:A3)")
        .formula("B5", "=AVERAGE(A1:A2)")
        .formula("B6", "=MAX(A1:A3)")
        .formula("B7", "=IF(A1 > A2, 1, 0)")
        .formula("B8", "=CONVERT(A1, 1EUR)")
        .formula("B9", "=A1 / A2")
        .formula("B10", "=A4 + A5")
        .formula("B11", "=A5 * 1month + A1")
        .formula("B12", "=$100 + 50EUR")
        .formula("B13", "=CONVERT(A3, 1EUR)");
    b.add_sheet("Other");
    b.formula("A1", "=Sheet1!A2 + Sheet1!A1")
        .formula("A2", "=SUM(Sheet1!A2:A3) * 2");
    b
}

/// Every registered function called with a handful of generic argument
/// shapes, one call per cell in column E. Returns the cells and the
/// function each one calls.
pub fn registry_workbook() -> (Book, Vec<(String, &'static str)>) {
    let registry = FunctionRegistry::standard();
    let mut b = Book::new();
    b.num("A1", 3.0, "")
        .num("A2", 2.5, "")
        .num("A3", 4.0, "m")
        .num("A4", 50.0, "cm")
        .text("A5", "abc")
        .num("A6", 1.0, "")
        .num("A7", 0.05, "")
        .num("A8", 45000.0, "")
        .num("B1", 1.0, "")
        .num("B2", 2.0, "")
        .num("B3", 4.0, "")
        .num("C1", 1.0, "m")
        .num("C2", 2.0, "m")
        .num("C3", 3.5, "m")
        // Booleans: a cell, and a range mixing them with a number.
        .boolean("A9", true)
        .boolean("D1", true)
        .num("D2", 2.0, "")
        .boolean("D3", false);
    let shapes: [&[&str]; 13] = [
        &["A1", "A2", "A6", "A1", "A2"],
        &["A2", "A1", "A1", "A6", "A1"],
        &["A3", "A3", "A3", "A3", "A3"],
        &["A3", "A4", "A4", "A3", "A4"],
        &["B1:B3", "A1", "B1:B3", "A6", "A1"],
        &["C1:C3", "C1:C3", "A3", "A3", "A3"],
        &["A5", "A1", "A2", "A5", "A1"],
        &["A7", "A1", "A8", "A6", "A6"],
        &["A8", "A6", "A1", "A1", "A1"],
        &["A6>0", "A3", "A4", "A1", "A2"],
        // Booleans as arguments: a boolean cell, literals, and a range
        // holding booleans and a number.
        &["A9", "A1", "A2", "A9", "A1"],
        &["TRUE", "A6", "FALSE", "A1", "A9"],
        &["D1:D3", "A9", "D1:D3", "TRUE", "A1"],
    ];
    let mut row = 1;
    let mut cells = Vec::new();
    for spec in registry.specs() {
        for count in 0..=5usize {
            if !spec.arity.accepts(count) {
                continue;
            }
            let shape_list: Vec<&[&str]> = if count == 0 {
                vec![&[]]
            } else {
                shapes.to_vec()
            };
            for shape in shape_list {
                let formula = format!("={}({})", spec.name, shape[..count].join(", "));
                let address = format!("E{row}");
                b.formula(&address, &formula);
                cells.push((address, spec.name));
                row += 1;
            }
        }
        if matches!(spec.arity, Arity::Any | Arity::AtLeast(_)) {
            // A long argument list, too.
            let address = format!("E{row}");
            b.formula(
                &address,
                &format!("={}(A1, A2, A6, B1:B3, A1, A2)", spec.name),
            );
            cells.push((address, spec.name));
            row += 1;
        }
    }
    (b, cells)
}

/// An executable of this name on PATH, if there is one.
pub fn program_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// A fresh directory for one run of an external spreadsheet program
/// (LibreOffice profiles must not be shared between concurrent runs).
pub fn scratch_dir(label: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "unicel-oracle-{label}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Rows and fields of a CSV text (quoted fields, doubled quotes).
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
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

/// Load, recalculate and plan the example workbooks.
pub fn example_plans() -> Vec<(String, ExportPlan)> {
    // The repository's example workbooks (the files the app bundles).
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths: Vec<_> = std::fs::read_dir(&examples)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "usheet"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let mut workbook = unicel_core::formats::WorkbookFile::load_from_file(&path)
                .unwrap()
                .to_workbook()
                .unwrap();
            recalculate(&mut workbook);
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            (name, unicel_core::formats::excel::plan_export(&workbook))
        })
        .collect()
}

/// Date and money functions with realistic arguments, planned for export:
/// every one is exported as a formula (this fails, naming the reason, if
/// one became a value) and satisfies the fidelity invariant. Returns the
/// plan and the number of formulas, which are in D1 downwards.
pub fn dates_and_money_plan() -> (ExportPlan, usize) {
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

    (plan, formulas.len())
}

/// Every workbook the export checks cover, planned: the fidelity workbook,
/// cross-sheet formulas, dates and money, currencies at user-set rates, the
/// example workbooks and every
/// registered function. File-name stem and plan.
pub fn check_plans() -> Vec<(String, ExportPlan)> {
    let mut plans = vec![
        ("fidelity".to_string(), fidelity_workbook().plan()),
        ("cross_sheet".to_string(), cross_sheet_workbook().plan()),
        ("dates_and_money".to_string(), dates_and_money_plan().0),
        ("user_rates".to_string(), user_rates_workbook().plan()),
    ];
    plans.extend(
        example_plans()
            .into_iter()
            .map(|(name, plan)| (format!("example_{name}"), plan)),
    );
    plans.push(("all_functions".to_string(), registry_workbook().0.plan()));
    plans
}

/// The failure count and the number of formulas checked, as the self-check
/// sheet (`write_plan_with_check`) shows them in B1 and B2.
pub fn check_sheet_totals(rows: &[Vec<String>]) -> (usize, usize) {
    let cell = |row: usize| {
        rows.get(row)
            .and_then(|r| r.get(1))
            .and_then(|text| text.trim().parse::<f64>().ok())
            .unwrap_or_else(|| panic!("no number in B{} of the check sheet: {rows:?}", row + 1))
            as usize
    };
    (cell(0), cell(1))
}

/// How many formulas of a plan the self-check sheet lists.
pub fn checked_formulas(plan: &ExportPlan) -> usize {
    plan.sheets
        .iter()
        .flat_map(|s| &s.cells)
        .filter(|c| c.excel_formula().is_some() && !c.is_volatile())
        .filter(|c| match &c.value {
            ExportValue::Empty => false,
            ExportValue::Text(text) => !text.chars().any(char::is_control),
            _ => true,
        })
        .count()
}
