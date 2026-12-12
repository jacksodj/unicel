//! Property-based checks of the formula language: printing and parsing
//! round-trip (decision D16), operator precedence (decision D12), and that
//! neither the parser nor the evaluator panics on any input. The generated
//! formulas include references and ranges qualified with sheet names,
//! quoted or bare.

mod prop_support;

use prop_support::*;
use proptest::prelude::*;
use std::collections::HashMap;
use unicel_lib::core::address::CellRange;
use unicel_lib::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, EvalValue, Evaluator, Expr,
    NoContext,
};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::Unit;

/// A fixed grid A1:C3 with numbers (with and without units), text and a
/// blank, plus two names.
struct MapContext(HashMap<CellAddr, CellContent>);

fn context() -> MapContext {
    let number = |x: f64, symbol: &str| CellContent::Number(x, unit(symbol));
    MapContext(HashMap::from([
        (CellAddr::new("A", 1), number(3.0, "m")),
        (CellAddr::new("A", 2), number(250.0, "cm")),
        (CellAddr::new("A", 3), number(2.0, "ft")),
        (
            CellAddr::new("B", 1),
            CellContent::Number(4.0, Unit::dimensionless()),
        ),
        (
            CellAddr::new("B", 2),
            CellContent::Number(0.0, Unit::dimensionless()),
        ),
        (CellAddr::new("B", 3), number(7.0, "s")),
        (CellAddr::new("C", 1), CellContent::Text("note".to_string())),
        (CellAddr::new("C", 2), CellContent::Empty),
        (
            CellAddr::new("C", 3),
            CellContent::Error("#DIV/0!".to_string()),
        ),
    ]))
}

impl EvalContext for MapContext {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.0.get(addr).cloned().unwrap_or(CellContent::Missing))
    }

    /// The stored cells inside the rectangle, row by row, as the contract
    /// asks (and as a sheet answers): the cost is the map's size, not the
    /// rectangle's area, so the generated ranges can be as wide as any
    /// reference.
    fn range(&self, range: &CellRange) -> Result<Vec<(CellAddr, CellContent)>, EvalError> {
        let mut cells: Vec<(CellAddr, CellContent)> = self
            .0
            .iter()
            .filter(|(addr, _)| range.contains(addr))
            .map(|(addr, content)| (addr.clone(), content.clone()))
            .collect();
        cells.sort_by_key(|(addr, _)| (addr.row, addr.col_number().unwrap_or(0)));
        Ok(cells)
    }

    /// One other sheet, `Data`, holding the same cells (any case of the
    /// name finds it); every other sheet is missing.
    fn sheet_cell(&self, sheet: &str, addr: &CellAddr) -> Result<CellContent, EvalError> {
        if sheet.eq_ignore_ascii_case("data") {
            self.cell(addr)
        } else {
            Err(EvalError::CellNotFound(format!("no sheet {sheet}")))
        }
    }

    fn sheet_range(
        &self,
        sheet: &str,
        range: &CellRange,
    ) -> Result<Vec<(CellAddr, CellContent)>, EvalError> {
        if sheet.eq_ignore_ascii_case("data") {
            self.range(range)
        } else {
            Err(EvalError::CellNotFound(format!("no sheet {sheet}")))
        }
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        match name {
            "x" => Ok(EvalResult::new(2.0, unit("m"))),
            "rate" => Ok(EvalResult::scalar(0.5)),
            _ => Err(EvalError::NamedRefNotFound(name.to_string())),
        }
    }
}

/// Functions the generated formulas call (all registered).
const FUNCTIONS: &[&str] = &[
    "SUM", "MAX", "MIN", "AVERAGE", "COUNT", "ABS", "ROUND", "IF", "AND", "OR", "NOT", "SQRT",
    "POWER", "MOD",
];

fn column() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => proptest::sample::select(vec!["A", "B", "C"]).prop_map(str::to_string),
        1 => "[A-Z]{1,3}",
    ]
}

fn cell_ref() -> impl Strategy<Value = Expr> {
    (column(), prop_oneof![4 => 1usize..=3, 1 => 1usize..10_000])
        .prop_map(|(c, r)| Expr::cell_ref(c, r))
}

/// A sheet name: plain identifiers that stand bare, names Excel needs
/// quoted (spaces, apostrophes, a leading digit, names that read as a cell
/// or R1C1 reference or a boolean), and arbitrary text.
fn sheet_name() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => proptest::sample::select(vec![
            "Data", "data", "DATA", "Sheet2", "Sheet10", "_x", "Rate", "Cost",
            "My Sheet", "Bob's", "'", "2024", "A1", "Q1", "xfd9", "R1C1", "r", "RC",
            "TRUE", "false", "x.y", "a!b", "Données", "SUM",
        ])
        .prop_map(str::to_string),
        1 => "[A-Za-z_][A-Za-z0-9_]{0,6}",
        1 => "[ -~]{1,8}",
        1 => "\\PC{1,6}",
    ]
}

/// A cell reference qualified with a sheet name (`Data!A1`).
fn sheet_cell_ref() -> impl Strategy<Value = Expr> {
    (sheet_name(), cell_ref()).prop_map(|(sheet, cell)| Expr::sheet_ref(sheet, cell))
}

/// A range on another sheet (`'My Sheet'!A1:B3`).
fn sheet_range() -> impl Strategy<Value = Expr> {
    (sheet_name(), range_corner(), range_corner())
        .prop_map(|(sheet, a, b)| Expr::sheet_ref(sheet, Expr::range(a, b)))
}

/// A range corner: anywhere a cell reference can point (up to column ZZZ
/// and row 9,999), so ranges span up to about 180 million cells.
fn range_corner() -> impl Strategy<Value = Expr> {
    cell_ref()
}

/// A literal that prints as itself (numbers are non-negative: `-3` reads
/// back as the negation of `3`).
fn number() -> impl Strategy<Value = f64> {
    prop_oneof![
        (0u32..1000).prop_map(f64::from),
        0.0..1e6f64,
        (0u32..1000).prop_map(|n| f64::from(n) / 8.0),
    ]
}

fn leaf() -> impl Strategy<Value = Expr> {
    let unit_symbols: Vec<&str> = POOL.iter().map(|(s, _)| *s).chain(["$"]).collect();
    prop_oneof![
        3 => number().prop_map(Expr::number),
        3 => (number(), proptest::sample::select(unit_symbols)).prop_map(|(v, u)| Expr::number_with_unit(v, u)),
        1 => "[ -~]{0,6}".prop_map(Expr::string),
        1 => "\"{0,2}[a\"]{0,3}\\PC{0,3}".prop_map(Expr::string),
        1 => any::<bool>().prop_map(Expr::boolean),
        3 => cell_ref(),
        2 => sheet_cell_ref(),
        1 => prop_oneof![Just("x".to_string()), Just("rate".to_string()), "[a-z_][a-z0-9_]{0,5}"]
            .prop_map(Expr::named_ref),
    ]
}

fn expr() -> impl Strategy<Value = Expr> {
    leaf().prop_recursive(5, 48, 4, |inner| {
        let argument = prop_oneof![
            4 => inner.clone(),
            // Corners range as widely as references do: a range costs the
            // cells it holds, not its area (decision O9 resolved).
            1 => (range_corner(), range_corner()).prop_map(|(a, b)| Expr::range(a, b)),
            1 => sheet_range(),
        ];
        prop_oneof![
            6 => (inner.clone(), inner.clone(), 0..15u8).prop_map(|(l, r, op)| binary(op, l, r)),
            1 => inner.clone().prop_map(Expr::negate),
            1 => inner.clone().prop_map(Expr::new_not),
            2 => (
                proptest::sample::select(FUNCTIONS),
                proptest::collection::vec(argument, 0..4)
            )
                .prop_map(|(name, args)| Expr::function(name, args)),
        ]
    })
}

fn binary(op: u8, l: Expr, r: Expr) -> Expr {
    match op {
        0 => Expr::new_add(l, r),
        1 => Expr::new_subtract(l, r),
        2 => Expr::new_multiply(l, r),
        3 => Expr::new_divide(l, r),
        4 => Expr::new_power(l, r),
        5 => Expr::new_concat(l, r),
        6 => Expr::greater_than(l, r),
        7 => Expr::less_than(l, r),
        8 => Expr::greater_or_equal(l, r),
        9 => Expr::less_or_equal(l, r),
        10 => Expr::equal(l, r),
        11 => Expr::not_equal(l, r),
        12 => Expr::and(l, r),
        13 => Expr::or(l, r),
        _ => Expr::new_add(l, r),
    }
}

/// The tree the printer promises to read back: the logical nodes become the
/// `AND`, `OR` and `NOT` functions (see `ast.rs` Display and D16).
fn as_printed(expr: &Expr) -> Expr {
    match expr {
        Expr::And(l, r) => Expr::function("AND", vec![as_printed(l), as_printed(r)]),
        Expr::Or(l, r) => Expr::function("OR", vec![as_printed(l), as_printed(r)]),
        Expr::Not(e) => Expr::function("NOT", vec![as_printed(e)]),
        other => other.map_children(&mut as_printed),
    }
}

/// `expr` with every unqualified cell reference and range read from
/// `sheet` instead.
fn qualify(expr: &Expr, sheet: &str) -> Expr {
    match expr {
        Expr::CellRef { .. } | Expr::Range { .. } => Expr::sheet_ref(sheet, expr.clone()),
        other => other.map_children(&mut |child| qualify(child, sheet)),
    }
}

/// Two evaluation outcomes agree: same number (NaN equals NaN), text or
/// boolean,
/// same unit and warning; or both errors with the same Excel code.
fn same_outcome(a: &Result<EvalResult, EvalError>, b: &Result<EvalResult, EvalError>) -> bool {
    match (a, b) {
        (Ok(x), Ok(y)) => {
            let values = match (&x.value, &y.value) {
                (EvalValue::Number(p), EvalValue::Number(q)) => {
                    p == q || (p.is_nan() && q.is_nan())
                }
                (EvalValue::Text(p), EvalValue::Text(q)) => p == q,
                (EvalValue::Boolean(p), EvalValue::Boolean(q)) => p == q,
                _ => false,
            };
            values && x.unit == y.unit && x.warning == y.warning
        }
        (Err(x), Err(y)) => x.excel_code() == y.excel_code(),
        _ => false,
    }
}

fn eval(expr: &Expr) -> Result<EvalResult, EvalError> {
    let context = context();
    Evaluator::with_context(library(), &context).eval(expr)
}

fn eval_text(formula: &str) -> Result<EvalResult, EvalError> {
    eval(&parse_formula(formula).unwrap_or_else(|e| panic!("{formula} parses: {e}")))
}

/// Print a non-negative operand; negative ones in parentheses.
fn operand(x: f64) -> String {
    if x < 0.0 {
        format!("({})", x)
    } else {
        x.to_string()
    }
}

proptest! {
    #![proptest_config(cases(512))]

    /// Printing a tree and parsing it back gives the same tree (with the
    /// logical nodes in their function form), printing is a fixed point,
    /// and both trees evaluate alike.
    #[test]
    fn printed_formulas_parse_back(ast in expr()) {
        let printed = format!("={}", ast);
        let parsed = parse_formula(&printed);
        prop_assert!(parsed.is_ok(), "{} does not parse: {:?}", printed, parsed.err());
        let parsed = parsed.unwrap();
        prop_assert_eq!(&parsed, &as_printed(&ast), "{}", printed);
        prop_assert_eq!(format!("={}", parsed), printed.clone());

        let (original, reparsed) = (eval(&ast), eval(&parsed));
        prop_assert!(
            same_outcome(&original, &reparsed),
            "{}: {:?} vs {:?}", printed, original, reparsed
        );
    }

    /// A reference qualified with the name of a sheet holding the same
    /// cells reads exactly what the unqualified one reads: values, units,
    /// warnings and error kinds, for single cells and for ranges.
    #[test]
    fn qualified_references_read_like_local_ones(ast in expr(), upper in any::<bool>()) {
        let sheet = if upper { "DATA" } else { "data" };
        let qualified = qualify(&ast, sheet);
        let (local, remote) = (eval(&ast), eval(&qualified));
        prop_assert!(
            same_outcome(&local, &remote),
            "{} = {:?} but {} = {:?}", ast, local, qualified, remote
        );
    }

    /// Evaluating any generated tree never panics, with or without cells.
    #[test]
    fn evaluation_never_panics(ast in expr()) {
        let _ = Evaluator::new(library()).eval(&ast);
        let _ = Evaluator::with_context(library(), &NoContext).eval(&ast);
        let _ = eval(&ast);
    }

    /// The parser never panics on arbitrary text, and whatever parses also
    /// evaluates without panicking.
    #[test]
    fn parser_never_panics_on_any_text(text in "\\PC{0,40}") {
        if let Ok(ast) = parse_formula(&text) {
            let _ = eval(&ast);
        }
    }

    /// The same, on text drawn from the formula alphabet, where far more
    /// inputs get deep into the grammar.
    #[test]
    fn parser_never_panics_on_formula_like_text(
        text in "=?[0-9A-Ca-c$%.:,()\"+\\-*/^&=<> ]{0,30}|=?(SUM|IF|AND|MAX|ROUND|NOT)\\([0-9A-C:,()+\\-*/^&=<>\" mftsTRUEFALS]{0,24}|=?[A-Ca-c' !]{0,8}![0-9A-C:,()+'! ]{0,12}",
    ) {
        if let Ok(ast) = parse_formula(&text) {
            let _ = eval(&ast);
            let printed = format!("={}", ast);
            // Whatever the parser accepted prints to something it accepts.
            let reparsed = parse_formula(&printed);
            prop_assert!(reparsed.is_ok(), "{:?} parsed, but its print {:?} does not", text, printed);
        }
    }

    /// D12: `*` and `/` bind tighter than `+` and `-`; operators of one
    /// level associate to the left; `^` is left-associative; unary minus
    /// binds tighter than `^`; comparison is the loosest.
    #[test]
    fn operators_follow_excel_precedence(a in 1u32..50, b in 1u32..50, c in 1u32..6) {
        let (a, b, c) = (operand(f64::from(a)), operand(f64::from(b)), operand(f64::from(c)));
        let pairs = [
            (format!("={a}+{b}*{c}"), format!("={a}+({b}*{c})")),
            (format!("={a}-{b}/{c}"), format!("={a}-({b}/{c})")),
            (format!("={a}-{b}-{c}"), format!("=({a}-{b})-{c}")),
            (format!("={a}/{b}/{c}"), format!("=({a}/{b})/{c}")),
            (format!("={a}*{b}^{c}"), format!("={a}*({b}^{c})")),
            (format!("=-{a}^2"), format!("=(-{a})^2")),
            (format!("=-{a}^{c}"), format!("=(-{a})^{c}")),
            (format!("={a}^{b}^{c}"), format!("=({a}^{b})^{c}")),
            (format!("={a}+{b}={c}"), format!("=({a}+{b})={c}")),
            (format!("={a}&{b}+{c}"), format!("={a}&({b}+{c})")),
            (format!("={a}&{b}={a}&{b}"), format!("=({a}&{b})=({a}&{b})")),
            (format!("={a}<{b}+{c}"), format!("={a}<({b}+{c})")),
            (format!("={a}*{b}%"), format!("={a}*({b}%)")),
        ];
        for (bare, grouped) in pairs {
            let (x, y) = (eval_text(&bare), eval_text(&grouped));
            prop_assert!(same_outcome(&x, &y), "{} = {:?} but {} = {:?}", bare, x, grouped, y);
        }
        // And against plain f64 arithmetic.
        let (fa, fb, fc): (f64, f64, f64) = (a.parse().unwrap(), b.parse().unwrap(), c.parse().unwrap());
        prop_assert_eq!(eval_text(&format!("={a}+{b}*{c}")).unwrap().as_number(), Some(fa + fb * fc));
        prop_assert_eq!(eval_text(&format!("=-{a}^2")).unwrap().as_number(), Some((-fa).powi(2)));
        prop_assert_eq!(
            eval_text(&format!("={a}^{b}^{c}")).unwrap().as_number(),
            Some(fa.powf(fb).powf(fc))
        );
    }
}

/// Regression (fixed): `Expr::Or` prints as `OR(...)` but evaluated
/// differently: the node failed on a text cell, which the `OR` function
/// ignores (as Excel does). The logical nodes now evaluate through the
/// functions they print as.
#[test]
fn regression_logical_nodes_mean_what_they_print_as() {
    let node = Expr::or(Expr::boolean(true), Expr::cell_ref("C", 1));
    let printed = parse_formula(&format!("={}", node)).unwrap();
    assert!(same_outcome(&eval(&node), &eval(&printed)));
    assert_eq!(eval(&node).unwrap().as_bool(), Some(true));
}

/// Regression (fixed): compound units listed their dimensions in HashMap
/// order, so evaluating the same formula twice could give units that are
/// not `==` (and serialise differently).
#[test]
fn regression_equal_units_compare_equal() {
    let formula = parse_formula("=2B * 3s * 4kg / 5USD").unwrap();
    let first = eval(&formula).unwrap();
    for _ in 0..50 {
        assert_eq!(eval(&formula).unwrap().unit, first.unit);
    }
}
