//! Model-based checks of the sheet: dependency ordering, incremental
//! recalculation against a full rebuild, cycle rejection, structural edits,
//! and the address arithmetic underneath; and the same for workbooks whose
//! formulas read other sheets.
//!
//! The model is a list of cells laid out three to a row (A, B, C), where a
//! formula only refers to cells earlier in the list, so the sheet is
//! acyclic by construction. Formulas are rendered from the model through an
//! address mapping, which gives an independent oracle for what a structural
//! edit must do to the formula text.

mod prop_support;

use prop_support::*;
use proptest::prelude::*;
use std::collections::{BTreeSet, HashMap};
use unicel_lib::core::address::{column_to_number, number_to_column, CellRange};
use unicel_lib::core::cell::{Cell, CellValue};
use unicel_lib::core::formula::Expr;
use unicel_lib::core::table::{CellAddr, DependencyGraph, Sheet, SheetError};
use unicel_lib::core::workbook::{Workbook, WorkbookError};

const COLUMNS: usize = 3;
const LENGTHS: &[&str] = &["m", "cm", "mm", "km", "ft", "in"];

/// Where model cell `i` lives.
fn position(i: usize) -> (usize, usize) {
    (i % COLUMNS + 1, i / COLUMNS + 1)
}

fn address(i: usize) -> CellAddr {
    let (col, row) = position(i);
    CellAddr::new(number_to_column(col).unwrap(), row)
}

#[derive(Debug, Clone)]
enum Formula {
    Add(usize, usize),
    Subtract(usize, usize),
    Scale(usize, u8),
    Halve(usize),
    Product(usize, usize),
    Max(usize, usize),
    /// `SUM` over the rectangle spanned by two earlier cells.
    Sum(usize, usize),
}

#[derive(Debug, Clone)]
enum Spec {
    Literal(f64, &'static str),
    Formula(Formula),
}

impl Formula {
    /// The formula as an expression, with cell `i` at `place(i)`.
    fn expr(&self, place: &dyn Fn(usize) -> (usize, usize)) -> Expr {
        let cell = |i: usize| {
            let (col, row) = place(i);
            Expr::cell_ref(number_to_column(col).unwrap(), row)
        };
        match *self {
            Formula::Add(a, b) => Expr::new_add(cell(a), cell(b)),
            Formula::Subtract(a, b) => Expr::new_subtract(cell(a), cell(b)),
            Formula::Scale(a, k) => Expr::new_multiply(cell(a), Expr::number(f64::from(k))),
            Formula::Halve(a) => Expr::new_divide(cell(a), Expr::number(2.0)),
            Formula::Product(a, b) => Expr::new_multiply(cell(a), cell(b)),
            Formula::Max(a, b) => Expr::function("MAX", vec![cell(a), cell(b)]),
            Formula::Sum(a, b) => Expr::function("SUM", vec![Expr::range(cell(a), cell(b))]),
        }
    }

    /// Model cells this formula reads.
    fn reads(&self) -> BTreeSet<usize> {
        match *self {
            Formula::Add(a, b)
            | Formula::Subtract(a, b)
            | Formula::Product(a, b)
            | Formula::Max(a, b) => BTreeSet::from([a, b]),
            Formula::Scale(a, _) | Formula::Halve(a) => BTreeSet::from([a]),
            Formula::Sum(a, b) => rectangle(a, b),
        }
    }
}

/// Model cells inside the rectangle spanned by cells `a` and `b` (cells
/// with no model entry are simply absent from the sheet).
fn rectangle(a: usize, b: usize) -> BTreeSet<usize> {
    let ((ca, ra), (cb, rb)) = (position(a), position(b));
    let (cols, rows) = (ca.min(cb)..=ca.max(cb), ra.min(rb)..=ra.max(rb));
    rows.flat_map(|row| cols.clone().map(move |col| (row - 1) * COLUMNS + col - 1))
        .collect()
}

fn formula_text(formula: &Formula, place: &dyn Fn(usize) -> (usize, usize)) -> String {
    format!("={}", formula.expr(place))
}

/// A formula for cell `index` over earlier cells.
fn formula_for(index: usize) -> impl Strategy<Value = Formula> {
    let earlier = 0..index;
    let pair = (earlier.clone(), earlier.clone());
    prop_oneof![
        pair.clone().prop_map(|(a, b)| Formula::Add(a, b)),
        pair.clone().prop_map(|(a, b)| Formula::Subtract(a, b)),
        (earlier.clone(), 1u8..10).prop_map(|(a, k)| Formula::Scale(a, k)),
        earlier.clone().prop_map(Formula::Halve),
        pair.clone().prop_map(|(a, b)| Formula::Product(a, b)),
        pair.clone().prop_map(|(a, b)| Formula::Max(a, b)),
        // Only rectangles that lie wholly before this cell (else the range
        // would include the cell itself or a later one).
        pair.prop_map(move |(a, b)| {
            if rectangle(a, b).iter().all(|&i| i < index) {
                Formula::Sum(a, b)
            } else {
                Formula::Add(a, b)
            }
        }),
    ]
}

fn literal() -> impl Strategy<Value = Spec> {
    (-1000i32..1000, proptest::sample::select(LENGTHS))
        .prop_map(|(n, u)| Spec::Literal(f64::from(n) / 4.0, u))
}

/// A literal for a later change: usually a length, sometimes seconds (a
/// different dimension, so dependents fail soft with a warning).
fn new_literal() -> impl Strategy<Value = Spec> {
    prop_oneof![
        4 => literal(),
        1 => (-1000i32..1000).prop_map(|n| Spec::Literal(f64::from(n), "s")),
    ]
}

/// A random acyclic sheet of 1 to `max` cells; cell 0 is a literal.
fn model(max: usize) -> impl Strategy<Value = Vec<Spec>> {
    (1..=max).prop_flat_map(|n| {
        let cells: Vec<BoxedStrategy<Spec>> = (0..n)
            .map(|i| {
                if i == 0 {
                    literal().boxed()
                } else {
                    prop_oneof![
                        2 => literal(),
                        3 => formula_for(i).prop_map(Spec::Formula),
                    ]
                    .boxed()
                }
            })
            .collect();
        cells
    })
}

fn cell_for(spec: &Spec, place: &dyn Fn(usize) -> (usize, usize)) -> Cell {
    match spec {
        Spec::Literal(x, u) => Cell::new(*x, unit(u)),
        Spec::Formula(f) => Cell::with_formula(formula_text(f, place)),
    }
}

/// Build the sheet from scratch and calculate every formula.
fn build(model: &[Spec]) -> Sheet {
    let mut sheet = Sheet::new();
    for (i, spec) in model.iter().enumerate() {
        sheet.set(address(i), cell_for(spec, &position)).unwrap();
    }
    let all: Vec<CellAddr> = (0..model.len()).map(address).collect();
    sheet.recalculate(&all).unwrap();
    sheet
}

/// What a cell shows: formula text, value, unit and warning.
type Snapshot = HashMap<CellAddr, (Option<String>, CellValue, String, Option<String>)>;

fn snapshot(sheet: &Sheet) -> Snapshot {
    sheet
        .cell_addresses()
        .into_iter()
        .map(|addr| {
            let cell = sheet.get(&addr).unwrap();
            let state = (
                cell.formula().map(str::to_string),
                cell.value().clone(),
                cell.storage_unit().canonical().to_string(),
                cell.warning().map(str::to_string),
            );
            (addr, state)
        })
        .collect()
}

fn literal_indices(model: &[Spec]) -> Vec<usize> {
    (0..model.len())
        .filter(|&i| matches!(model[i], Spec::Literal(..)))
        .collect()
}

/// Every cell that reads `start`, directly or through others, plus `start`.
fn downstream(model: &[Spec], start: &BTreeSet<usize>) -> BTreeSet<usize> {
    let mut reached = start.clone();
    for (i, spec) in model.iter().enumerate() {
        if let Spec::Formula(f) = spec {
            if f.reads().iter().any(|r| reached.contains(r)) {
                reached.insert(i);
            }
        }
    }
    reached
}

proptest! {
    #![proptest_config(cases(64))]

    /// The recalculation order holds exactly the changed cells and their
    /// transitive dependents, each after all of its precedents. A `SUM`
    /// is registered either cell by cell or as one rectangle; the order is
    /// the same either way.
    #[test]
    fn calculation_order_respects_dependencies(
        (model, changed) in model(20).prop_flat_map(|m| {
            let n = m.len();
            (Just(m), proptest::collection::btree_set(0..n, 1..=n.min(4)))
        }),
        as_rectangles in any::<bool>(),
    ) {
        let mut graph = DependencyGraph::new();
        for (i, spec) in model.iter().enumerate() {
            match spec {
                Spec::Formula(Formula::Sum(a, b)) if as_rectangles => {
                    let range = CellRange::new(&address(*a), &address(*b)).unwrap();
                    graph.add_range_dependency(address(i), range);
                }
                Spec::Formula(f) => {
                    for r in f.reads() {
                        graph.add_dependency(address(i), address(r));
                    }
                }
                Spec::Literal(..) => {}
            }
        }
        let changed_addrs: Vec<CellAddr> = changed.iter().map(|&i| address(i)).collect();
        let order = graph.calculation_order(&changed_addrs);

        let expected: BTreeSet<CellAddr> = downstream(&model, &changed).into_iter().map(address).collect();
        let actual: BTreeSet<CellAddr> = order.iter().cloned().collect();
        prop_assert_eq!(actual.len(), order.len(), "duplicates in {:?}", order);
        prop_assert_eq!(&actual, &expected);

        let at: HashMap<&CellAddr, usize> = order.iter().enumerate().map(|(p, a)| (a, p)).collect();
        for (i, spec) in model.iter().enumerate() {
            if let (Spec::Formula(f), Some(&p)) = (spec, at.get(&address(i))) {
                for r in f.reads() {
                    if let Some(&q) = at.get(&address(r)) {
                        prop_assert!(q < p, "{} computed before its input {}", address(i), address(r));
                    }
                }
            }
        }
    }

    /// Changing one literal and recalculating from it gives exactly what a
    /// sheet built from scratch with the new contents computes.
    #[test]
    fn incremental_recalculation_matches_a_rebuild(
        model in model(20),
        pick in any::<proptest::sample::Index>(),
        replacement in new_literal(),
    ) {
        let target = *pick.get(&literal_indices(&model));
        let mut sheet = build(&model);
        sheet.set(address(target), cell_for(&replacement, &position)).unwrap();
        sheet.recalculate(&[address(target)]).unwrap();

        let mut changed = model.clone();
        changed[target] = replacement;
        prop_assert_eq!(snapshot(&sheet), snapshot(&build(&changed)));
    }

    /// A formula that would close a cycle is rejected with
    /// `CircularReference`, leaves every cell as it was, and leaves the
    /// dependency graph as it was (a later edit still recalculates
    /// correctly).
    #[test]
    fn cycles_are_rejected_without_side_effects(
        model in model(20),
        target_pick in any::<proptest::sample::Index>(),
        back_pick in any::<proptest::sample::Index>(),
        literal_pick in any::<proptest::sample::Index>(),
        replacement in new_literal(),
    ) {
        let target = target_pick.index(model.len());
        let back: Vec<usize> = downstream(&model, &BTreeSet::from([target])).into_iter().collect();
        let back = *back_pick.get(&back);

        let mut sheet = build(&model);
        let before = snapshot(&sheet);
        let cyclic = Cell::with_formula(format!("={} + 1", address(back)));
        let result = sheet.set(address(target), cyclic);
        prop_assert!(
            matches!(result, Err(SheetError::CircularReference(_))),
            "{} = {} + 1 gave {:?}", address(target), address(back), result
        );
        prop_assert_eq!(&snapshot(&sheet), &before);

        let changed_index = *literal_pick.get(&literal_indices(&model));
        sheet.set(address(changed_index), cell_for(&replacement, &position)).unwrap();
        sheet.recalculate(&[address(changed_index)]).unwrap();
        let mut changed = model.clone();
        changed[changed_index] = replacement;
        prop_assert_eq!(snapshot(&sheet), snapshot(&build(&changed)));
    }

    /// Inserting a row moves cells below it down, rewrites every formula as
    /// if the model had been laid out that way, and changes no value;
    /// deleting the row again restores the sheet exactly.
    #[test]
    fn inserting_then_deleting_a_row_is_the_identity(model in model(20), at_row in 1usize..9) {
        let mut sheet = build(&model);
        let before = snapshot(&sheet);

        sheet.insert_row_before(at_row).unwrap();
        let moved = |i: usize| {
            let (col, row) = position(i);
            (col, if row >= at_row { row + 1 } else { row })
        };
        check_moved(&sheet, &model, &before, &moved)?;

        sheet.delete_row(at_row).unwrap();
        prop_assert_eq!(snapshot(&sheet), before);
    }

    /// The same for columns.
    #[test]
    fn inserting_then_deleting_a_column_is_the_identity(model in model(20), at_col in 1usize..5) {
        let mut sheet = build(&model);
        let before = snapshot(&sheet);
        let letter = number_to_column(at_col).unwrap();

        sheet.insert_column_before(&letter).unwrap();
        let moved = |i: usize| {
            let (col, row) = position(i);
            (if col >= at_col { col + 1 } else { col }, row)
        };
        check_moved(&sheet, &model, &before, &moved)?;

        sheet.delete_column(&letter).unwrap();
        prop_assert_eq!(snapshot(&sheet), before);
    }

    /// Column letters and numbers convert both ways.
    #[test]
    fn column_letters_round_trip(n in 1usize..1_000_000) {
        let letters = number_to_column(n).unwrap();
        prop_assert!(letters.chars().all(|c| c.is_ascii_uppercase()));
        prop_assert_eq!(column_to_number(&letters).unwrap(), n);
        prop_assert_eq!(number_to_column(column_to_number(&letters).unwrap()).unwrap(), letters);
    }

    /// An address prints and parses back to itself (in either case).
    #[test]
    fn addresses_round_trip(col in 1usize..20_000, row in 0usize..2_000_000) {
        let addr = CellAddr::new(number_to_column(col).unwrap(), row);
        prop_assert_eq!(CellAddr::parse(&addr.to_string()).unwrap(), addr.clone());
        prop_assert_eq!(CellAddr::parse(&addr.to_string().to_lowercase()).unwrap(), addr.clone());
        prop_assert_eq!(addr.col_number().unwrap(), col);
    }

    /// A range has width x height addresses, all distinct and all inside it,
    /// in row-major order; nothing just outside is contained.
    #[test]
    fn ranges_enumerate_their_rectangle(
        (c1, r1, c2, r2) in (1usize..60, 1usize..60, 1usize..60, 1usize..60),
    ) {
        let a = CellAddr::new(number_to_column(c1).unwrap(), r1);
        let b = CellAddr::new(number_to_column(c2).unwrap(), r2);
        let range = CellRange::new(&a, &b).unwrap();
        prop_assert_eq!(&range, &CellRange::new(&b, &a).unwrap());

        let addresses: Vec<CellAddr> = range.addresses().collect();
        prop_assert_eq!(range.width(), c1.abs_diff(c2) + 1);
        prop_assert_eq!(range.height(), r1.abs_diff(r2) + 1);
        prop_assert_eq!(addresses.len(), range.len());
        prop_assert_eq!(range.len(), range.width() * range.height());
        prop_assert_eq!(addresses.iter().collect::<BTreeSet<_>>().len(), addresses.len());
        for addr in &addresses {
            prop_assert!(range.contains(addr), "{} not in its own range", addr);
        }
        let keys: Vec<(usize, usize)> =
            addresses.iter().map(|a| (a.row, a.col_number().unwrap())).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        prop_assert_eq!(keys, sorted, "not row-major");

        let (lo_c, hi_c, lo_r, hi_r) = (c1.min(c2), c1.max(c2), r1.min(r2), r1.max(r2));
        let outside = [
            (hi_c + 1, lo_r),
            (lo_c, hi_r + 1),
            (lo_c.saturating_sub(1), lo_r),
            (lo_c, lo_r.saturating_sub(1)),
        ];
        for (col, row) in outside {
            if col >= 1 && (col, row) != (lo_c, lo_r) {
                let addr = CellAddr::new(number_to_column(col).unwrap(), row);
                prop_assert!(!range.contains(&addr), "{} wrongly contained", addr);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Aggregates over sparse sheets and large ranges, against a naive oracle
// ---------------------------------------------------------------------------

/// What a stored cell of a sparse sheet holds.
#[derive(Debug, Clone)]
enum Stored {
    Number(i32),
    Text(&'static str),
    EmptyText,
    Empty,
    Error,
}

/// Stored cells by `(column, row)`.
type SparseCells = Vec<((usize, usize), Stored)>;

/// A sparse sheet: cells scattered over A1:AN80, every number in one unit
/// (plain or metres, so the oracle needs no conversion).
fn sparse_sheet() -> impl Strategy<Value = (SparseCells, bool)> {
    let stored = prop_oneof![
        6 => (-50i32..50).prop_map(Stored::Number),
        1 => proptest::sample::select(vec!["a", "b", "x y"]).prop_map(Stored::Text),
        1 => Just(Stored::EmptyText),
        1 => Just(Stored::Empty),
        1 => Just(Stored::Error),
    ];
    (
        proptest::collection::btree_map((1usize..=40, 1usize..=80), stored, 0..60),
        any::<bool>(),
    )
        .prop_map(|(cells, metres)| (cells.into_iter().collect(), metres))
}

/// A range corner: usually near the data, sometimes anywhere up to column
/// ZZZ and row 1,000,000.
fn corner() -> impl Strategy<Value = (usize, usize)> {
    prop_oneof![
        3 => (1usize..=45, 1usize..=90),
        1 => (1usize..=18_278, 1usize..=1_000_000),
    ]
}

proptest! {
    #![proptest_config(cases(64))]

    /// Every aggregate over a range equals the same aggregate computed
    /// naively from the stored cells inside the rectangle, however large
    /// the rectangle.
    #[test]
    fn aggregates_over_any_range_match_a_naive_oracle(
        (cells, metres) in sparse_sheet(),
        a in corner(),
        b in corner(),
    ) {
        let number_unit = if metres { unit("m") } else { unicel_lib::core::units::Unit::dimensionless() };
        let mut sheet = Sheet::new();
        for ((col, row), stored) in &cells {
            let cell = match stored {
                Stored::Number(n) => Cell::new(f64::from(*n), number_unit.clone()),
                Stored::Text(t) => Cell::with_text(*t),
                Stored::EmptyText => Cell::with_text(""),
                Stored::Empty => Cell::empty(),
                Stored::Error => {
                    let mut cell = Cell::empty();
                    cell.set_error("#DIV/0!", "Division by zero".to_string());
                    cell
                }
            };
            sheet.set(CellAddr::new(number_to_column(*col).unwrap(), *row), cell).unwrap();
        }

        let addr = |(col, row): (usize, usize)| CellAddr::new(number_to_column(col).unwrap(), row);
        let range = CellRange::new(&addr(a), &addr(b)).unwrap();
        let text = format!("{}:{}", addr(a), addr(b));

        // The oracle: the stored cells inside, row by row.
        let mut inside: Vec<(&(usize, usize), &Stored)> = cells
            .iter()
            .filter(|((col, row), _)| range.contains_position(*row, *col))
            .map(|(position, stored)| (position, stored))
            .collect();
        inside.sort_by_key(|((col, row), _)| (*row, *col));
        let numbers: Vec<f64> = inside
            .iter()
            .filter_map(|(_, s)| match s { Stored::Number(n) => Some(f64::from(*n)), _ => None })
            .collect();
        let filled = inside
            .iter()
            .filter(|(_, s)| !matches!(s, Stored::Empty | Stored::EmptyText))
            .count();
        let counted = inside.iter().filter(|(_, s)| !matches!(s, Stored::Empty)).count();
        let blanks = range.area().unwrap() - filled;
        let numbers_unit = if numbers.is_empty() || !metres { "" } else { "m" };

        let eval = |formula: String| sheet.evaluate_formula_result(&formula, None);
        let number = |formula: String| -> Result<(f64, String), String> {
            let result = eval(formula.clone()).map_err(|e| e.to_string())?;
            match result.value {
                unicel_lib::core::formula::EvalValue::Number(n) => {
                    Ok((n, result.unit.canonical().to_string()))
                }
                other => Err(format!("{formula} gave {other:?}")),
            }
        };
        let expect = |formula: String, value: f64, unit: &str| -> Result<(), TestCaseError> {
            let actual = number(formula.clone());
            prop_assert_eq!(actual, Ok((value, unit.to_string())), "{}", formula);
            Ok(())
        };

        expect(format!("=SUM({text})"), numbers.iter().sum(), numbers_unit)?;
        expect(format!("=COUNT({text})"), numbers.len() as f64, "")?;
        expect(format!("=COUNTA({text})"), counted as f64, "")?;
        expect(format!("=COUNTBLANK({text})"), blanks as f64, "")?;
        expect(format!("=COUNTIF({text}, \"\")"), blanks as f64, "")?;
        let positive: Vec<f64> = numbers.iter().copied().filter(|n| *n > 0.0).collect();
        expect(format!("=SUMIF({text}, \">0\")"), positive.iter().sum(), numbers_unit)?;
        expect(format!("=COUNTIF({text}, \">0\")"), positive.len() as f64, "")?;
        if numbers.is_empty() {
            let failed = number(format!("=MIN({text})")).is_err();
            prop_assert!(failed, "MIN over no numbers");
            let failed = number(format!("=MAX({text})")).is_err();
            prop_assert!(failed, "MAX over no numbers");
            let failed = number(format!("=AVERAGE({text})")).is_err();
            prop_assert!(failed, "AVERAGE over no numbers");
        } else {
            let min = numbers.iter().copied().fold(f64::INFINITY, f64::min);
            let max = numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let mean = numbers.iter().sum::<f64>() / numbers.len() as f64;
            expect(format!("=MIN({text})"), min, numbers_unit)?;
            expect(format!("=MAX({text})"), max, numbers_unit)?;
            expect(format!("=AVERAGE({text})"), mean, numbers_unit)?;
        }
    }
}

/// After a structural edit, model cell `i` is at `moved(i)`, its formula is
/// the model's formula rendered with the moved layout, and its value, unit
/// and warning are unchanged.
fn check_moved(
    sheet: &Sheet,
    model: &[Spec],
    before: &Snapshot,
    moved: &dyn Fn(usize) -> (usize, usize),
) -> Result<(), TestCaseError> {
    prop_assert_eq!(sheet.cell_count(), model.len());
    for (i, spec) in model.iter().enumerate() {
        let (col, row) = moved(i);
        let addr = CellAddr::new(number_to_column(col).unwrap(), row);
        let cell = sheet.get(&addr);
        prop_assert!(
            cell.is_some(),
            "cell {} did not move to {}",
            address(i),
            addr
        );
        let cell = cell.unwrap();
        if let Spec::Formula(f) = spec {
            let expected = formula_text(f, moved);
            prop_assert_eq!(cell.formula(), Some(expected.as_str()));
        }
        let (_, value, unit, warning) = &before[&address(i)];
        prop_assert_eq!(
            cell.value(),
            value,
            "value of {} (was {})",
            addr,
            address(i)
        );
        prop_assert_eq!(cell.storage_unit().canonical(), unit.as_str());
        prop_assert_eq!(cell.warning(), warning.as_deref());
    }
    Ok(())
}

// Regression tests for defects the properties above found (all fixed).

fn metres(x: f64) -> Cell {
    Cell::new(x, unit("m"))
}

/// Deleting a row or column moved the following cells in HashMap order, so
/// a cell could be overwritten before it moved: with three cells below the
/// deleted row, one was lost. Row heights and column widths had the same
/// defect.
#[test]
fn regression_deleting_a_row_or_column_keeps_every_later_cell() {
    let mut sheet = Sheet::new();
    for row in 1..=6 {
        sheet
            .set(CellAddr::new("A", row), metres(row as f64))
            .unwrap();
        sheet
            .set(
                CellAddr::new(number_to_column(row).unwrap(), 9),
                metres(row as f64),
            )
            .unwrap();
        sheet.set_row_height(row, row as f64);
        sheet.set_column_width(number_to_column(row).unwrap(), row as f64);
    }
    sheet.delete_row(2).unwrap();
    sheet.delete_column("B").unwrap();
    for (row, expected) in [(1, 1.0), (2, 3.0), (3, 4.0), (4, 5.0), (5, 6.0)] {
        assert_eq!(
            sheet.get(&CellAddr::new("A", row)).unwrap().as_number(),
            Some(expected)
        );
        assert_eq!(sheet.get_row_height(row), Some(expected));
    }
    for (col, expected) in [("A", 1.0), ("B", 3.0), ("C", 4.0), ("D", 5.0), ("E", 6.0)] {
        assert_eq!(
            sheet.get(&CellAddr::new(col, 8)).unwrap().as_number(),
            Some(expected)
        );
        assert_eq!(sheet.get_column_width(col), Some(expected));
    }
}

/// Inserting a row or column rewrote every formula with a fresh cell, so
/// every formula in the sheet lost its value (and display unit) until
/// something recalculated it.
#[test]
fn regression_inserting_a_row_keeps_formula_values() {
    let mut sheet = Sheet::new();
    sheet.set(CellAddr::new("A", 1), metres(2.0)).unwrap();
    sheet
        .set(CellAddr::new("A", 2), Cell::with_formula("=A1 * 3"))
        .unwrap();
    sheet.recalculate(&[CellAddr::new("A", 2)]).unwrap();
    sheet.insert_row_before(1).unwrap();
    let moved = sheet.get(&CellAddr::new("A", 3)).unwrap();
    assert_eq!(moved.formula(), Some("=A2 * 3"));
    assert_eq!(moved.as_number(), Some(6.0));
    assert_eq!(moved.storage_unit().canonical(), "m");
}

/// A formula rejected as circular still replaced the cell's dependencies,
/// so the cell stopped updating when its real inputs changed.
#[test]
fn regression_rejected_cycle_keeps_the_old_dependencies() {
    let mut sheet = Sheet::new();
    let (a1, a2) = (CellAddr::new("A", 1), CellAddr::new("A", 2));
    sheet.set(a1.clone(), metres(2.0)).unwrap();
    sheet
        .set(a2.clone(), Cell::with_formula("=A1 * 3"))
        .unwrap();
    sheet.recalculate(std::slice::from_ref(&a2)).unwrap();

    let rejected = sheet.set(a2.clone(), Cell::with_formula("=A2 + 1"));
    assert!(matches!(rejected, Err(SheetError::CircularReference(_))));

    sheet.set(a1.clone(), metres(5.0)).unwrap();
    sheet.recalculate(&[a1]).unwrap();
    assert_eq!(sheet.get(&a2).unwrap().as_number(), Some(15.0));
}

// ---------------------------------------------------------------------------
// Workbooks of several sheets: references across sheets
// ---------------------------------------------------------------------------

/// The sheets of the multi-sheet model; one name needs quotes.
const SHEETS: [&str; 3] = ["Alpha", "Beta Two", "Gamma"];

/// A workbook model: cells in a global order, cell `g` on sheet
/// `g % sheets` at the position of local index `g / sheets` (three to a
/// row). A formula refers only to earlier cells, on any sheet, so the
/// workbook is acyclic by construction.
#[derive(Debug, Clone)]
struct Book {
    sheets: usize,
}

impl Book {
    fn sheet_of(&self, g: usize) -> usize {
        g % self.sheets
    }

    fn address_of(&self, g: usize) -> CellAddr {
        address(g / self.sheets)
    }

    /// Cells of sheet `sheet` inside the rectangle spanned by cells `a`
    /// and `b` (both on that sheet), as global indices.
    fn rectangle_on(&self, sheet: usize, a: usize, b: usize) -> BTreeSet<usize> {
        rectangle(a / self.sheets, b / self.sheets)
            .into_iter()
            .map(|local| local * self.sheets + sheet)
            .collect()
    }

    /// The reference cell `from` makes to cell `to`: unqualified on the
    /// same sheet (or, for odd `to`, qualified with the sheet's own name),
    /// qualified on another, in upper or lower case by parity.
    fn reference(&self, from: usize, to: usize) -> Expr {
        let cell = {
            let a = self.address_of(to);
            Expr::cell_ref(a.col, a.row)
        };
        let sheet = self.sheet_of(to);
        if sheet == self.sheet_of(from) && to.is_multiple_of(2) {
            return cell;
        }
        Expr::sheet_ref(self.sheet_name(sheet, to), cell)
    }

    fn sheet_name(&self, sheet: usize, salt: usize) -> String {
        if salt % 3 == 1 {
            SHEETS[sheet].to_uppercase()
        } else {
            SHEETS[sheet].to_string()
        }
    }

    fn formula(&self, g: usize, formula: &BookFormula) -> String {
        let r = |to: usize| self.reference(g, to);
        let expr = match *formula {
            BookFormula::Add(a, b) => Expr::new_add(r(a), r(b)),
            BookFormula::Scale(a, k) => Expr::new_multiply(r(a), Expr::number(f64::from(k))),
            BookFormula::Max(a, b) => Expr::function("MAX", vec![r(a), r(b)]),
            BookFormula::Sum(sheet, a, b) => {
                let range = Expr::range(
                    Expr::cell_ref(self.address_of(a).col, self.address_of(a).row),
                    Expr::cell_ref(self.address_of(b).col, self.address_of(b).row),
                );
                let range = if sheet == self.sheet_of(g) {
                    range
                } else {
                    Expr::sheet_ref(self.sheet_name(sheet, g), range)
                };
                Expr::function("SUM", vec![range])
            }
        };
        format!("={expr}")
    }
}

#[derive(Debug, Clone)]
enum BookFormula {
    Add(usize, usize),
    Scale(usize, u8),
    Max(usize, usize),
    /// `SUM` over the rectangle on `sheet` spanned by two of its cells.
    Sum(usize, usize, usize),
}

#[derive(Debug, Clone)]
enum BookSpec {
    Literal(f64, &'static str),
    Formula(BookFormula),
}

#[derive(Debug, Clone)]
struct BookModel {
    sheets: usize,
    cells: Vec<BookSpec>,
}

impl BookModel {
    fn book(&self) -> Book {
        Book {
            sheets: self.sheets,
        }
    }

    fn reads(&self, g: usize) -> BTreeSet<usize> {
        match &self.cells[g] {
            BookSpec::Literal(..) => BTreeSet::new(),
            BookSpec::Formula(f) => match *f {
                BookFormula::Add(a, b) | BookFormula::Max(a, b) => BTreeSet::from([a, b]),
                BookFormula::Scale(a, _) => BTreeSet::from([a]),
                BookFormula::Sum(sheet, a, b) => self.book().rectangle_on(sheet, a, b),
            },
        }
    }

    fn cell(&self, g: usize) -> Cell {
        match &self.cells[g] {
            BookSpec::Literal(x, u) => Cell::new(*x, unit(u)),
            BookSpec::Formula(f) => Cell::with_formula(self.book().formula(g, f)),
        }
    }

    fn literals(&self) -> Vec<usize> {
        (0..self.cells.len())
            .filter(|&g| matches!(self.cells[g], BookSpec::Literal(..)))
            .collect()
    }

    /// Every cell that reads `start`, directly or through others, plus it.
    fn downstream(&self, start: usize) -> BTreeSet<usize> {
        let mut reached = BTreeSet::from([start]);
        for g in 0..self.cells.len() {
            if self.reads(g).iter().any(|r| reached.contains(r)) {
                reached.insert(g);
            }
        }
        reached
    }
}

fn book_formula(sheets: usize, g: usize) -> impl Strategy<Value = BookFormula> {
    let earlier = 0..g;
    let pair = (earlier.clone(), earlier.clone());
    prop_oneof![
        pair.clone().prop_map(|(a, b)| BookFormula::Add(a, b)),
        (earlier.clone(), 1u8..10).prop_map(|(a, k)| BookFormula::Scale(a, k)),
        pair.clone().prop_map(|(a, b)| BookFormula::Max(a, b)),
        // A rectangle on the sheet of `a`, wholly before this cell.
        pair.prop_map(move |(a, b)| {
            let sheet = a % sheets;
            let b = (b / sheets) * sheets + sheet;
            let book = Book { sheets };
            if b < g && book.rectangle_on(sheet, a, b).iter().all(|&i| i < g) {
                BookFormula::Sum(sheet, a, b)
            } else {
                BookFormula::Add(a, a)
            }
        }),
    ]
}

/// A random acyclic workbook of two or three sheets and up to `max` cells.
fn book_model(max: usize) -> impl Strategy<Value = BookModel> {
    (2usize..=3, 1..=max).prop_flat_map(|(sheets, n)| {
        let cells: Vec<BoxedStrategy<BookSpec>> = (0..n)
            .map(|g| {
                let literal = literal().prop_map(|spec| match spec {
                    Spec::Literal(x, u) => BookSpec::Literal(x, u),
                    Spec::Formula(_) => unreachable!(),
                });
                if g == 0 {
                    literal.boxed()
                } else {
                    prop_oneof![
                        2 => literal,
                        3 => book_formula(sheets, g).prop_map(BookSpec::Formula),
                    ]
                    .boxed()
                }
            })
            .collect();
        cells.prop_map(move |cells| BookModel { sheets, cells })
    })
}

/// Build the workbook by entering every cell in `order`, then calculate
/// everything once more from scratch.
fn build_book(model: &BookModel, order: &[usize]) -> Workbook {
    let mut wb = Workbook::new("prop");
    wb.rename_sheet(0, SHEETS[0]).unwrap();
    for name in &SHEETS[1..model.sheets] {
        wb.add_sheet_with_name(*name).unwrap();
    }
    let book = model.book();
    for &g in order {
        wb.set_cell(book.sheet_of(g), book.address_of(g), model.cell(g))
            .unwrap_or_else(|e| panic!("cell {g}: {e}"));
    }
    wb.recalculate_all().unwrap();
    wb
}

fn book_snapshot(wb: &Workbook) -> Vec<(usize, Snapshot)> {
    (0..wb.sheet_count())
        .map(|i| (i, snapshot(wb.get_sheet(i).unwrap())))
        .collect()
}

proptest! {
    #![proptest_config(cases(64))]

    /// Changing one literal of a workbook whose formulas read other sheets
    /// (cells and ranges, quoted names, any case) recalculates exactly what
    /// a workbook built from scratch with the new contents computes; and
    /// entering the cells in any order gives the same workbook.
    #[test]
    fn incremental_recalculation_across_sheets_matches_a_rebuild(
        model in book_model(24),
        pick in any::<proptest::sample::Index>(),
        replacement in new_literal(),
        shuffle in Just(()).prop_perturb(|_, mut rng| rng.next_u64()),
    ) {
        let in_order: Vec<usize> = (0..model.cells.len()).collect();
        let mut wb = build_book(&model, &in_order);

        // Any entry order: dependents entered before what they read.
        let mut shuffled = in_order.clone();
        let mut state = shuffle | 1;
        for i in (1..shuffled.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            shuffled.swap(i, (state % (i as u64 + 1)) as usize);
        }
        prop_assert_eq!(book_snapshot(&build_book(&model, &shuffled)), book_snapshot(&wb));

        let target = *pick.get(&model.literals());
        let Spec::Literal(x, u) = replacement else { unreachable!() };
        let mut changed = model.clone();
        changed.cells[target] = BookSpec::Literal(x, u);
        let book = model.book();
        wb.set_cell(book.sheet_of(target), book.address_of(target), changed.cell(target)).unwrap();

        prop_assert_eq!(book_snapshot(&wb), book_snapshot(&build_book(&changed, &in_order)));
    }

    /// A formula that would close a cycle through other sheets is refused
    /// with the circular-reference error, changes nothing, and leaves the
    /// dependencies as they were.
    #[test]
    fn cycles_across_sheets_are_rejected_without_side_effects(
        model in book_model(24),
        target_pick in any::<proptest::sample::Index>(),
        back_pick in any::<proptest::sample::Index>(),
        literal_pick in any::<proptest::sample::Index>(),
        replacement in new_literal(),
    ) {
        let in_order: Vec<usize> = (0..model.cells.len()).collect();
        let mut wb = build_book(&model, &in_order);
        let before = book_snapshot(&wb);
        let book = model.book();

        let target = target_pick.index(model.cells.len());
        let back: Vec<usize> = model.downstream(target).into_iter().collect();
        let back = *back_pick.get(&back);
        let cyclic = Cell::with_formula(format!("={} + 1", book.reference(target, back)));
        let result = wb.set_cell(book.sheet_of(target), book.address_of(target), cyclic);
        prop_assert!(
            matches!(result, Err(WorkbookError::Sheet(SheetError::CircularReference(_)))),
            "cell {} = cell {} + 1 gave {:?}", target, back, result
        );
        prop_assert_eq!(&book_snapshot(&wb), &before);

        let changed_index = *literal_pick.get(&model.literals());
        let Spec::Literal(x, u) = replacement else { unreachable!() };
        let mut changed = model.clone();
        changed.cells[changed_index] = BookSpec::Literal(x, u);
        wb.set_cell(
            book.sheet_of(changed_index),
            book.address_of(changed_index),
            changed.cell(changed_index),
        ).unwrap();
        prop_assert_eq!(book_snapshot(&wb), book_snapshot(&build_book(&changed, &in_order)));
    }
}
