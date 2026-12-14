//! Text functions: Excel's documented results, Unicode-safe positions,
//! numbers with units used as text, the unit-aware VALUE and TEXT formats.

use std::collections::HashMap;
use unicel_lib::core::formula::{
    parse_formula, CellContent, EvalContext, EvalError, EvalResult, Evaluator,
};
use unicel_lib::core::table::CellAddr;
use unicel_lib::core::units::{BaseDimension, Unit, UnitLibrary};

/// A context backed by a plain map of cells.
struct MapContext(HashMap<CellAddr, CellContent>);

impl EvalContext for MapContext {
    fn cell(&self, addr: &CellAddr) -> Result<CellContent, EvalError> {
        Ok(self.0.get(addr).cloned().unwrap_or(CellContent::Missing))
    }

    fn named(&self, name: &str) -> Result<EvalResult, EvalError> {
        Err(EvalError::NamedRefNotFound(name.to_string()))
    }
}

fn eval(formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr =
        parse_formula(formula).unwrap_or_else(|e| panic!("{} did not parse: {}", formula, e));
    Evaluator::new(&library).eval(&expr)
}

fn eval_with(context: &MapContext, formula: &str) -> Result<EvalResult, EvalError> {
    let library = UnitLibrary::new();
    let expr =
        parse_formula(formula).unwrap_or_else(|e| panic!("{} did not parse: {}", formula, e));
    Evaluator::with_context(&library, context).eval(&expr)
}

fn number(formula: &str) -> f64 {
    let result = eval(formula).unwrap_or_else(|e| panic!("{} failed: {}", formula, e));
    assert!(
        result.unit.is_dimensionless(),
        "{} should be dimensionless",
        formula
    );
    result
        .as_number()
        .unwrap_or_else(|| panic!("{} is not a number", formula))
}

fn text(formula: &str) -> String {
    eval(formula)
        .unwrap_or_else(|e| panic!("{} failed: {}", formula, e))
        .as_text()
        .unwrap_or_else(|| panic!("{} is not text", formula))
        .to_string()
}

fn text_with(context: &MapContext, formula: &str) -> String {
    eval_with(context, formula)
        .unwrap_or_else(|e| panic!("{} failed: {}", formula, e))
        .as_text()
        .unwrap_or_else(|| panic!("{} is not text", formula))
        .to_string()
}

/// The message of the `InvalidOperation` (`#VALUE!`) a formula must fail with.
fn invalid(formula: &str) -> String {
    match eval(formula) {
        Err(EvalError::InvalidOperation(message)) => message,
        other => panic!("{} should be an InvalidOperation, got {:?}", formula, other),
    }
}

/// `=TEXT(value, "format")`, with the format's quotes doubled for the formula.
fn formatted(value: &str, format: &str) -> String {
    text(&format!(
        "=TEXT({}, \"{}\")",
        value,
        format.replace('"', "\"\"")
    ))
}

fn metres(value: f64) -> CellContent {
    CellContent::Number(value, Unit::simple("m", BaseDimension::Length))
}

fn words(value: &str) -> CellContent {
    CellContent::Text(value.to_string())
}

/// A1:B2 = "a", 5 m / (blank), "d"; A3 is an empty cell; C1 holds an error.
fn sheet() -> MapContext {
    MapContext(HashMap::from([
        (CellAddr::new("A", 1), words("a")),
        (CellAddr::new("B", 1), metres(5.0)),
        (CellAddr::new("B", 2), words("d")),
        (CellAddr::new("A", 3), CellContent::Empty),
        (
            CellAddr::new("C", 1),
            CellContent::Error("boom".to_string()),
        ),
    ]))
}

// ---------------------------------------------------------------------------
// Joining
// ---------------------------------------------------------------------------

#[test]
fn concatenate_joins_single_values() {
    assert_eq!(
        text("=CONCATENATE(\"Stream population for \", \"brook trout\", \" is \", 32, \"/mile\")"),
        "Stream population for brook trout is 32/mile"
    );
    assert_eq!(text("=CONCATENATE(\"x\")"), "x");
    // A number with a unit reads as it displays.
    assert_eq!(text("=CONCATENATE(\"length: \", 5m)"), "length: 5 m");
    assert_eq!(text("=CONCATENATE(1.5, \"-\", 2)"), "1.5-2");
}

#[test]
fn concatenate_rejects_ranges_and_reads_blank_cells_as_empty() {
    let sheet = sheet();
    assert!(matches!(
        eval_with(&sheet, "=CONCATENATE(A1:B2)"),
        Err(EvalError::InvalidOperation(_))
    ));
    assert_eq!(text_with(&sheet, "=CONCATENATE(A1, A2, A3, B2)"), "ad");
    assert!(invalid("=CONCATENATE()").contains("at least 1 argument"));
}

#[test]
fn concat_joins_ranges_row_by_row_and_skips_blanks() {
    let sheet = sheet();
    assert_eq!(text_with(&sheet, "=CONCAT(A1:B2)"), "a5 md");
    assert_eq!(
        text_with(&sheet, "=CONCAT(\"<\", A1:B2, \">\", 7)"),
        "<a5 md>7"
    );
    assert_eq!(text("=CONCAT(\"The\", \" \", \"sun\")"), "The sun");
    assert!(matches!(
        eval_with(&sheet, "=CONCAT(A1:C1)"),
        Err(EvalError::InvalidOperation(_))
    ));
}

#[test]
fn textjoin_puts_a_delimiter_between_values() {
    let sheet = sheet();
    assert_eq!(
        text("=TEXTJOIN(\", \", TRUE, \"US Dollar\", \"Australian Dollar\", \"Chinese Yuan\")"),
        "US Dollar, Australian Dollar, Chinese Yuan"
    );
    // ignore_empty skips blank cells and empty strings; otherwise they keep
    // their place.
    assert_eq!(
        text_with(&sheet, "=TEXTJOIN(\"|\", TRUE, A1:B2)"),
        "a|5 m|d"
    );
    assert_eq!(
        text_with(&sheet, "=TEXTJOIN(\"|\", FALSE, A1:B2)"),
        "a|5 m||d"
    );
    assert_eq!(text("=TEXTJOIN(\"-\", TRUE, \"a\", \"\", \"b\")"), "a-b");
    assert_eq!(text("=TEXTJOIN(\"-\", FALSE, \"a\", \"\", \"b\")"), "a--b");
    assert_eq!(text("=TEXTJOIN(\" + \", 1, 2kg, 3kg)"), "2 kg + 3 kg");
    assert_eq!(text("=TEXTJOIN(\"\", TRUE, \"a\", \"b\")"), "ab");
}

#[test]
fn textjoin_errors() {
    assert!(invalid("=TEXTJOIN(\",\", TRUE)").contains("at least 3 arguments"));
    // ignore_empty is a condition, not text.
    invalid("=TEXTJOIN(\",\", \"yes\", \"a\")");
    assert!(matches!(
        eval_with(&sheet(), "=TEXTJOIN(\",\", TRUE, A1:C1)"),
        Err(EvalError::InvalidOperation(_))
    ));
}

// ---------------------------------------------------------------------------
// Slicing and measuring
// ---------------------------------------------------------------------------

#[test]
fn left_right_mid_match_excel() {
    assert_eq!(text("=LEFT(\"Sale Price\", 4)"), "Sale");
    assert_eq!(text("=LEFT(\"Sweden\")"), "S");
    assert_eq!(text("=LEFT(\"abc\", 0)"), "");
    assert_eq!(text("=LEFT(\"abc\", 10)"), "abc");
    assert_eq!(text("=RIGHT(\"Sale Price\", 5)"), "Price");
    assert_eq!(text("=RIGHT(\"Stock Number\")"), "r");
    assert_eq!(text("=RIGHT(\"abc\", 10)"), "abc");
    assert_eq!(text("=RIGHT(\"abc\", 0)"), "");
    assert_eq!(text("=MID(\"Fluid Flow\", 1, 5)"), "Fluid");
    assert_eq!(text("=MID(\"Fluid Flow\", 7, 20)"), "Flow");
    assert_eq!(text("=MID(\"Fluid Flow\", 20, 5)"), "");
    assert_eq!(text("=MID(\"abc\", 2, 0)"), "");
}

#[test]
fn slicing_counts_characters_not_bytes() {
    assert_eq!(text("=LEFT(\"héllo wörld\", 2)"), "hé");
    assert_eq!(text("=RIGHT(\"héllo wörld\", 4)"), "örld");
    assert_eq!(text("=MID(\"héllo wörld\", 2, 7)"), "éllo wö");
    assert_eq!(text("=LEFT(\"🎉🚀x\", 2)"), "🎉🚀");
    assert_eq!(text("=RIGHT(\"wörld 🎉\")"), "🎉");
    assert_eq!(text("=MID(\"a🎉b🚀c\", 2, 3)"), "🎉b🚀");
    assert_eq!(number("=LEN(\"héllo wörld\")"), 11.0);
    assert_eq!(number("=LEN(\"🎉🚀\")"), 2.0);
    assert_eq!(text("=REPLACE(\"a🎉c\", 2, 1, \"é\")"), "aéc");
    assert_eq!(number("=CODE(\"🎉\")"), 127_881.0);
}

#[test]
fn slicing_reads_numbers_with_their_unit() {
    assert_eq!(text("=LEFT(12.5kg, 4)"), "12.5");
    assert_eq!(text("=RIGHT(12.5kg, 2)"), "kg");
    assert_eq!(text("=MID(5m, 3, 1)"), "m");
    assert_eq!(number("=LEN(5m)"), 3.0);
    assert_eq!(number("=LEN(1234)"), 4.0);
}

#[test]
fn slicing_errors() {
    assert!(invalid("=LEFT(\"abc\", -1)").contains("negative"));
    assert!(invalid("=RIGHT(\"abc\", -1)").contains("negative"));
    assert!(invalid("=MID(\"abc\", 0, 1)").contains("at least 1"));
    assert!(invalid("=MID(\"abc\", 1, -1)").contains("negative"));
    // Counts are pure whole numbers: a unit or a fraction is an error.
    assert!(invalid("=LEFT(\"abc\", 2m)").contains("dimensionless"));
    assert!(invalid("=LEFT(\"abc\", 1.5)").contains("whole number"));
    assert!(invalid("=MID(\"abc\", \"x\", 1)").contains("requires a number"));
    assert!(invalid("=MID(\"abc\", 1)").contains("exactly 3 arguments"));
}

#[test]
fn len_counts_every_character() {
    assert_eq!(number("=LEN(\"Phoenix, AZ\")"), 11.0);
    assert_eq!(number("=LEN(\"     One   \")"), 11.0);
    assert_eq!(number("=LEN(\"\")"), 0.0);
    // A blank cell is empty text.
    let sheet = sheet();
    assert_eq!(
        eval_with(&sheet, "=LEN(A3)").unwrap().as_number(),
        Some(0.0)
    );
    assert_eq!(
        eval_with(&sheet, "=LEN(Z9)").unwrap().as_number(),
        Some(0.0)
    );
    assert_eq!(
        eval_with(&sheet, "=LEN(B1)").unwrap().as_number(),
        Some(3.0)
    );
    assert!(eval_with(&sheet, "=LEN(C1)").is_err());
    assert!(invalid("=LEN()").contains("exactly 1 argument"));
}

// ---------------------------------------------------------------------------
// Case and spacing
// ---------------------------------------------------------------------------

#[test]
fn upper_lower_proper_match_excel() {
    assert_eq!(text("=UPPER(\"total\")"), "TOTAL");
    assert_eq!(text("=UPPER(\"Yield\")"), "YIELD");
    assert_eq!(text("=UPPER(\"héllo\")"), "HÉLLO");
    assert_eq!(text("=LOWER(\"E. E. Cummings\")"), "e. e. cummings");
    assert_eq!(text("=LOWER(\"Apt. 2B\")"), "apt. 2b");
    assert_eq!(text("=LOWER(\"WÖRLD\")"), "wörld");
    assert_eq!(text("=PROPER(\"this is a TITLE\")"), "This Is A Title");
    assert_eq!(text("=PROPER(\"2-way street\")"), "2-Way Street");
    assert_eq!(text("=PROPER(\"76BudGet\")"), "76Budget");
    assert_eq!(text("=PROPER(\"élan vital\")"), "Élan Vital");
    assert_eq!(text("=PROPER(\"\")"), "");
}

#[test]
fn case_functions_read_units_and_check_arguments() {
    assert_eq!(text("=UPPER(5km)"), "5 KM");
    assert_eq!(text("=LOWER(5GB)"), "5 gb");
    assert_eq!(text("=PROPER(5km)"), "5 Km");
    assert!(invalid("=UPPER()").contains("exactly 1 argument"));
    assert!(invalid("=LOWER(\"a\", \"b\")").contains("exactly 1 argument"));
    assert!(invalid("=PROPER()").contains("exactly 1 argument"));
}

#[test]
fn trim_collapses_spaces() {
    assert_eq!(
        text("=TRIM(\" First Quarter Earnings \")"),
        "First Quarter Earnings"
    );
    assert_eq!(text("=TRIM(\"  a   b    c  \")"), "a b c");
    assert_eq!(text("=TRIM(\"    \")"), "");
    assert_eq!(text("=TRIM(5m)"), "5 m");
    assert!(invalid("=TRIM()").contains("exactly 1 argument"));
}

// ---------------------------------------------------------------------------
// Replacing
// ---------------------------------------------------------------------------

#[test]
fn substitute_matches_excel() {
    assert_eq!(
        text("=SUBSTITUTE(\"Sales Data\", \"Sales\", \"Cost\")"),
        "Cost Data"
    );
    assert_eq!(
        text("=SUBSTITUTE(\"Quarter 1, 2008\", \"1\", \"2\", 1)"),
        "Quarter 2, 2008"
    );
    assert_eq!(
        text("=SUBSTITUTE(\"Quarter 1, 2011\", \"1\", \"2\", 3)"),
        "Quarter 1, 2012"
    );
    // Case-sensitive; a missing occurrence or empty old text changes nothing.
    assert_eq!(text("=SUBSTITUTE(\"aAa\", \"a\", \"x\")"), "xAx");
    assert_eq!(text("=SUBSTITUTE(\"abc\", \"b\", \"x\", 2)"), "abc");
    assert_eq!(text("=SUBSTITUTE(\"abc\", \"\", \"x\")"), "abc");
    assert_eq!(text("=SUBSTITUTE(\"aaa\", \"aa\", \"b\")"), "ba");
    assert_eq!(
        text("=SUBSTITUTE(\"héllo wörld\", \"ö\", \"o\")"),
        "héllo world"
    );
    assert_eq!(text("=SUBSTITUTE(5m, \"m\", \"metres\")"), "5 metres");
}

#[test]
fn substitute_errors() {
    assert!(invalid("=SUBSTITUTE(\"abc\", \"b\", \"x\", 0)").contains("at least 1"));
    assert!(invalid("=SUBSTITUTE(\"abc\", \"b\", \"x\", 1s)").contains("dimensionless"));
    assert!(invalid("=SUBSTITUTE(\"abc\", \"b\")").contains("3 to 4 arguments"));
}

#[test]
fn replace_matches_excel() {
    assert_eq!(text("=REPLACE(\"abcdefghijk\", 6, 5, \"*\")"), "abcde*k");
    assert_eq!(text("=REPLACE(\"2009\", 3, 2, \"10\")"), "2010");
    assert_eq!(text("=REPLACE(\"123456\", 1, 3, \"@\")"), "@456");
    // Zero characters inserts; a start past the end appends.
    assert_eq!(text("=REPLACE(\"abc\", 2, 0, \"-\")"), "a-bc");
    assert_eq!(text("=REPLACE(\"abc\", 10, 5, \"d\")"), "abcd");
    assert_eq!(text("=REPLACE(\"abc\", 2, 99, \"\")"), "a");
    assert_eq!(text("=REPLACE(5m, 1, 1, 7)"), "7 m");
}

#[test]
fn replace_errors() {
    assert!(invalid("=REPLACE(\"abc\", 0, 1, \"x\")").contains("at least 1"));
    assert!(invalid("=REPLACE(\"abc\", 1, -1, \"x\")").contains("negative"));
    assert!(invalid("=REPLACE(\"abc\", 1m, 1, \"x\")").contains("dimensionless"));
}

// ---------------------------------------------------------------------------
// Searching
// ---------------------------------------------------------------------------

#[test]
fn find_matches_excel() {
    assert_eq!(number("=FIND(\"M\", \"Miriam McGovern\")"), 1.0);
    assert_eq!(number("=FIND(\"m\", \"Miriam McGovern\")"), 6.0);
    assert_eq!(number("=FIND(\"M\", \"Miriam McGovern\", 3)"), 8.0);
    // Empty text is found at the start position.
    assert_eq!(number("=FIND(\"\", \"abc\")"), 1.0);
    assert_eq!(number("=FIND(\"\", \"abc\", 3)"), 3.0);
    // No wildcards: * and ? are ordinary characters.
    assert_eq!(number("=FIND(\"*\", \"a*b\")"), 2.0);
    assert_eq!(number("=FIND(\"?\", \"why?\")"), 4.0);
}

#[test]
fn find_counts_characters_and_reads_units() {
    assert_eq!(number("=FIND(\"ö\", \"héllo wörld\")"), 8.0);
    assert_eq!(number("=FIND(\"w\", \"héllo wörld\")"), 7.0);
    assert_eq!(number("=FIND(\"x\", \"🎉🚀x\")"), 3.0);
    assert_eq!(number("=FIND(\"🚀\", \"🎉🚀x\", 2)"), 2.0);
    assert_eq!(number("=FIND(\"kg\", 12.5kg)"), 6.0);
    assert_eq!(number("=FIND(5, 2500)"), 2.0);
}

#[test]
fn find_errors() {
    assert!(invalid("=FIND(\"z\", \"abc\")").contains("did not find"));
    assert!(invalid("=FIND(\"A\", \"abc\")").contains("did not find"));
    assert!(invalid("=FIND(\"a\", \"abc\", 2)").contains("did not find"));
    assert!(invalid("=FIND(\"a\", \"abc\", 0)").contains("at least 1"));
    assert!(invalid("=FIND(\"a\", \"abc\", 5)").contains("past the end"));
    assert!(invalid("=FIND(\"a\", \"abc\", 1m)").contains("dimensionless"));
    assert_eq!(
        eval("=FIND(\"z\", \"abc\")").unwrap_err().excel_code(),
        "#VALUE!"
    );
}

#[test]
fn search_matches_excel() {
    assert_eq!(number("=SEARCH(\"e\", \"Statements\", 6)"), 7.0);
    assert_eq!(number("=SEARCH(\"margin\", \"Profit Margin\")"), 8.0);
    assert_eq!(
        number("=SEARCH(\"\"\"\", \"The \"\"boss\"\" is here.\")"),
        5.0
    );
    assert_eq!(number("=SEARCH(\"M\", \"Miriam McGovern\", 2)"), 6.0);
    assert_eq!(number("=SEARCH(\"\", \"abc\")"), 1.0);
    assert_eq!(number("=SEARCH(\"WÖR\", \"héllo wörld\")"), 7.0);
    assert_eq!(number("=SEARCH(\"KG\", 12.5kg)"), 6.0);
}

#[test]
fn search_supports_wildcards_and_escapes() {
    assert_eq!(number("=SEARCH(\"b?d\", \"abcd bad\")"), 2.0);
    assert_eq!(number("=SEARCH(\"a*d\", \"xxabcd\")"), 3.0);
    assert_eq!(number("=SEARCH(\"*\", \"abc\")"), 1.0);
    assert_eq!(number("=SEARCH(\"c*\", \"abc\")"), 3.0);
    assert_eq!(number("=SEARCH(\"?\", \"🎉x\", 2)"), 2.0);
    assert_eq!(number("=SEARCH(\"p*t m*n\", \"Profit Margin\")"), 1.0);
    // ~ makes a wildcard literal.
    assert_eq!(number("=SEARCH(\"~?\", \"why? what?\")"), 4.0);
    assert_eq!(number("=SEARCH(\"~*\", \"2*3\")"), 2.0);
    assert_eq!(number("=SEARCH(\"~~\", \"a~b\")"), 2.0);
    assert_eq!(number("=SEARCH(\"~b\", \"a~b\")"), 2.0);
}

#[test]
fn search_errors() {
    assert!(invalid("=SEARCH(\"z\", \"abc\")").contains("did not find"));
    assert!(invalid("=SEARCH(\"a?c\", \"ac\")").contains("did not find"));
    assert!(invalid("=SEARCH(\"~*\", \"abc\")").contains("did not find"));
    assert!(invalid("=SEARCH(\"a\", \"abc\", 0)").contains("at least 1"));
    assert!(invalid("=SEARCH(\"a\", \"abc\", 9)").contains("past the end"));
    assert!(invalid("=SEARCH(\"a\")").contains("2 to 3 arguments"));
}

// ---------------------------------------------------------------------------
// Small functions
// ---------------------------------------------------------------------------

#[test]
fn rept_repeats_up_to_excels_limit() {
    assert_eq!(text("=REPT(\"*-\", 3)"), "*-*-*-");
    assert_eq!(text("=REPT(\"-\", 10)"), "----------");
    assert_eq!(text("=REPT(\"abc\", 0)"), "");
    assert_eq!(text("=REPT(\"é🎉\", 2)"), "é🎉é🎉");
    assert_eq!(text("=REPT(5m, 2)"), "5 m5 m");
    assert_eq!(number("=LEN(REPT(\"a\", 32767))"), 32_767.0);
    assert!(invalid("=REPT(\"a\", 32768)").contains("32767"));
    assert!(invalid("=REPT(\"ab\", 16384)").contains("32767"));
    // The limit counts characters, not bytes.
    assert_eq!(number("=LEN(REPT(\"é\", 32767))"), 32_767.0);
    assert!(invalid("=REPT(\"a\", -1)").contains("negative"));
    assert!(invalid("=REPT(\"a\", 2m)").contains("dimensionless"));
    assert!(invalid("=REPT(\"a\", 1000000000000)").contains("32767"));
}

#[test]
fn exact_compares_case_sensitively() {
    assert_eq!(
        eval("=EXACT(\"word\", \"word\")").unwrap().as_bool(),
        Some(true)
    );
    assert_eq!(
        eval("=EXACT(\"Word\", \"word\")").unwrap().as_bool(),
        Some(false)
    );
    assert_eq!(
        eval("=EXACT(\"w ord\", \"word\")").unwrap().as_bool(),
        Some(false)
    );
    assert_eq!(
        eval("=EXACT(\"héllo\", \"héllo\")").unwrap().as_bool(),
        Some(true)
    );
    assert_eq!(eval("=EXACT(5m, \"5 m\")").unwrap().as_bool(), Some(true));
    assert_eq!(eval("=EXACT(5m, 5)").unwrap().as_bool(), Some(false));
    assert!(invalid("=EXACT(\"a\")").contains("exactly 2 arguments"));
}

#[test]
fn t_keeps_text_only() {
    assert_eq!(text("=T(\"Rainfall\")"), "Rainfall");
    assert_eq!(text("=T(19)"), "");
    assert_eq!(text("=T(TRUE)"), "");
    assert_eq!(text("=T(5m)"), "");
    let sheet = sheet();
    assert_eq!(text_with(&sheet, "=T(A1)"), "a");
    assert_eq!(text_with(&sheet, "=T(B1)"), "");
    assert_eq!(text_with(&sheet, "=T(A3)"), "");
    assert!(eval_with(&sheet, "=T(C1)").is_err());
    assert!(invalid("=T()").contains("exactly 1 argument"));
}

#[test]
fn char_and_code_convert_between_codes_and_characters() {
    assert_eq!(text("=CHAR(65)"), "A");
    assert_eq!(text("=CHAR(33)"), "!");
    assert_eq!(text("=CHAR(233)"), "é");
    assert_eq!(text("=CHAR(255)"), "ÿ");
    assert_eq!(number("=LEN(CHAR(1))"), 1.0);
    assert_eq!(number("=CODE(\"A\")"), 65.0);
    assert_eq!(number("=CODE(\"!\")"), 33.0);
    assert_eq!(number("=CODE(\"Alphabet\")"), 65.0);
    assert_eq!(number("=CODE(\"é\")"), 233.0);
    assert_eq!(number("=CODE(CHAR(200))"), 200.0);
    assert_eq!(number("=CODE(5m)"), 53.0);
}

#[test]
fn char_and_code_errors() {
    assert!(invalid("=CHAR(0)").contains("between 1 and 255"));
    assert!(invalid("=CHAR(256)").contains("between 1 and 255"));
    assert!(invalid("=CHAR(-5)").contains("between 1 and 255"));
    assert!(invalid("=CHAR(65.5)").contains("whole number"));
    assert!(invalid("=CHAR(65m)").contains("dimensionless"));
    assert!(invalid("=CHAR(\"A\")").contains("requires a number"));
    assert!(invalid("=CODE(\"\")").contains("at least one character"));
}

// ---------------------------------------------------------------------------
// VALUE
// ---------------------------------------------------------------------------

/// VALUE of a text literal: the number and the unit as displayed.
fn value_of(input: &str) -> (f64, String) {
    let formula = format!("=VALUE(\"{}\")", input);
    let result = eval(&formula).unwrap_or_else(|e| panic!("{} failed: {}", formula, e));
    (
        result
            .as_number()
            .unwrap_or_else(|| panic!("{} is not a number", formula)),
        result.unit.to_string(),
    )
}

#[test]
fn value_reads_plain_numbers() {
    assert_eq!(value_of("42"), (42.0, String::new()));
    assert_eq!(value_of("3.5"), (3.5, String::new()));
    assert_eq!(value_of("-7"), (-7.0, String::new()));
    assert_eq!(value_of("+7"), (7.0, String::new()));
    assert_eq!(value_of("  12  "), (12.0, String::new()));
    assert_eq!(value_of(".5"), (0.5, String::new()));
    assert_eq!(value_of("1,234.5"), (1234.5, String::new()));
    assert_eq!(value_of("1,234,567"), (1_234_567.0, String::new()));
    assert_eq!(value_of("1.5e3"), (1500.0, String::new()));
    assert_eq!(value_of("2E-2"), (0.02, String::new()));
    assert!(eval("=VALUE(\"42\")").unwrap().unit.is_dimensionless());
}

#[test]
fn value_reads_units() {
    assert_eq!(value_of("5 m"), (5.0, "m".to_string()));
    assert_eq!(value_of("5m"), (5.0, "m".to_string()));
    assert_eq!(value_of("-2.5 kg"), (-2.5, "kg".to_string()));
    assert_eq!(value_of("50 mi/hr"), (50.0, "mi/hr".to_string()));
    assert_eq!(value_of("1,500 km"), (1500.0, "km".to_string()));
    assert_eq!(value_of("5 EUR"), (5.0, "EUR".to_string()));

    // The unit is a real one: the result converts and adds like any value.
    let sum = eval("=VALUE(\"5 m\") + 50cm").unwrap();
    assert_eq!(sum.as_number(), Some(5.5));
    assert_eq!(sum.unit.canonical(), "m");
    let literal = eval("=50mi/hr").unwrap();
    assert_eq!(eval("=VALUE(\"50 mi/hr\")").unwrap().unit, literal.unit);
}

#[test]
fn value_reads_percent_and_currency() {
    let percent = eval("=VALUE(\"15%\")").unwrap();
    assert_eq!(percent.as_number(), Some(0.15));
    assert_eq!(percent.unit, eval("=PERCENT(0.15)").unwrap().unit);
    assert_eq!(percent.unit, eval("=15%").unwrap().unit);
    assert_eq!(value_of("-2.5 %"), (-0.025, "%".to_string()));

    let dollars = eval("=VALUE(\"$15\")").unwrap();
    assert_eq!(dollars.as_number(), Some(15.0));
    assert_eq!(dollars.unit, eval("=$15").unwrap().unit);
    assert!(!dollars.unit.is_dimensionless());
    assert_eq!(
        eval("=VALUE(\"$1,234.50\")").unwrap().as_number(),
        Some(1234.5)
    );
    assert_eq!(eval("=VALUE(\"-$15\")").unwrap().as_number(), Some(-15.0));
    assert_eq!(eval("=VALUE(\"$-15\")").unwrap().as_number(), Some(-15.0));
    assert_eq!(eval("=VALUE(\"-$15\")").unwrap().unit, dollars.unit);
    assert_eq!(value_of("$15/hr"), (15.0, "$/hr".to_string()));
}

#[test]
fn value_returns_numbers_unchanged() {
    assert_eq!(number("=VALUE(42)"), 42.0);
    let length = eval("=VALUE(5m)").unwrap();
    assert_eq!(length.as_number(), Some(5.0));
    assert_eq!(length.unit.canonical(), "m");
    // Round trip through text.
    let round_trip = eval("=VALUE(5m & \"\")").unwrap();
    assert_eq!(round_trip, length);
    // A blank cell is zero, as in Excel.
    assert_eq!(
        eval_with(&sheet(), "=VALUE(A3)").unwrap().as_number(),
        Some(0.0)
    );
    assert_eq!(
        eval_with(&sheet(), "=VALUE(B1)").unwrap().unit.canonical(),
        "m"
    );
}

#[test]
fn value_rejects_text_that_is_not_a_number() {
    for input in [
        "",
        " ",
        "abc",
        "m",
        "5 parsecs",
        "1,23",
        "1234,567",
        "1,,234",
        "--5",
        "$",
        "$$5",
        "5 m 3",
        "$5 m",
        "1.2.3",
        "%",
        "5%%",
        "- 5",
    ] {
        let formula = format!("=VALUE(\"{}\")", input);
        match eval(&formula) {
            Err(EvalError::InvalidOperation(message)) => {
                assert!(message.contains("VALUE"), "{}: {}", formula, message)
            }
            other => panic!("{} should fail, got {:?}", formula, other),
        }
    }
    assert!(invalid("=VALUE()").contains("exactly 1 argument"));
}

// ---------------------------------------------------------------------------
// TEXT
// ---------------------------------------------------------------------------

#[test]
fn text_formats_digits_and_decimals() {
    assert_eq!(formatted("1234.567", "0"), "1235");
    assert_eq!(formatted("1234.567", "0.00"), "1234.57");
    assert_eq!(formatted("1234.567", "0.0"), "1234.6");
    assert_eq!(formatted("5", "0.00"), "5.00");
    assert_eq!(formatted("0.5", "0.00"), "0.50");
    assert_eq!(formatted("1234", "0000000"), "0001234");
    assert_eq!(formatted("7", "00"), "07");
    assert_eq!(formatted("123", "00"), "123");
    // # shows a digit only when there is one.
    assert_eq!(formatted("0.5", "#.00"), ".50");
    assert_eq!(formatted("12", "#"), "12");
    assert_eq!(formatted("0", "#"), "");
    assert_eq!(formatted("1.5", "0.0#"), "1.5");
    assert_eq!(formatted("1.256", "0.0#"), "1.26");
    assert_eq!(formatted("2", "0.0#"), "2.0");
    assert_eq!(formatted("3.14159", "0.###"), "3.142");
    assert_eq!(formatted("5", "0.#"), "5.");
    assert_eq!(formatted("12.5", ".00"), "12.50");
    assert_eq!(formatted("42", "General"), "42");
}

#[test]
fn text_rounds_half_away_from_zero() {
    assert_eq!(formatted("2.5", "0"), "3");
    assert_eq!(formatted("3.5", "0"), "4");
    assert_eq!(formatted("0.5", "0"), "1");
    assert_eq!(formatted("-2.5", "0"), "-3");
    assert_eq!(formatted("0.125", "0.00"), "0.13");
    assert_eq!(formatted("-0.125", "0.00"), "-0.13");
    // 1.005 is stored slightly below 1.005; Excel (15 digits) still rounds up.
    assert_eq!(formatted("1.005", "0.00"), "1.01");
    assert_eq!(formatted("2.675", "0.00"), "2.68");
    assert_eq!(formatted("999.995", "0.00"), "1000.00");
    assert_eq!(formatted("0.994", "0"), "1");
    assert_eq!(formatted("0.4", "0"), "0");
    assert_eq!(formatted("0.1+0.2", "0.0000000000"), "0.3000000000");
}

#[test]
fn text_formats_thousands_separators() {
    assert_eq!(formatted("1234.567", "#,##0.00"), "1,234.57");
    assert_eq!(formatted("1234.567", "#,##0"), "1,235");
    assert_eq!(formatted("1234567.891", "#,##0.00"), "1,234,567.89");
    assert_eq!(formatted("999", "#,##0"), "999");
    assert_eq!(formatted("1000", "#,##0"), "1,000");
    assert_eq!(formatted("0", "#,##0"), "0");
    assert_eq!(formatted("0", "#,##0.00"), "0.00");
    assert_eq!(formatted("999999.5", "#,##0"), "1,000,000");
    assert_eq!(formatted("5", "0,000"), "0,005");
    assert_eq!(formatted("-1234.567", "#,##0.00"), "-1,234.57");
    // A comma after the last digit scales by a thousand.
    assert_eq!(formatted("1234567", "#,##0,"), "1,235");
    assert_eq!(formatted("12345678", "0.0,,"), "12.3");
}

#[test]
fn text_formats_percentages() {
    assert_eq!(formatted("0.285", "0.0%"), "28.5%");
    assert_eq!(formatted("0.285", "0%"), "29%");
    assert_eq!(formatted("0.5", "0%"), "50%");
    assert_eq!(formatted("0.12345", "0.00%"), "12.35%");
    assert_eq!(formatted("1.5", "0%"), "150%");
    assert_eq!(formatted("-0.075", "0.0%"), "-7.5%");
    assert_eq!(formatted("12.5", "#,##0%"), "1,250%");
    // A percent value is the fraction it stands for.
    assert_eq!(formatted("15%", "0%"), "15%");
    assert_eq!(formatted("PERCENT(0.155)", "0.0%"), "15.5%");
}

#[test]
fn text_formats_scientific_notation() {
    assert_eq!(formatted("12200000", "0.00E+00"), "1.22E+07");
    assert_eq!(formatted("1234.567", "0.00E+00"), "1.23E+03");
    assert_eq!(formatted("0.000123", "0.00E+00"), "1.23E-04");
    assert_eq!(formatted("-0.000123", "0.00E+00"), "-1.23E-04");
    assert_eq!(formatted("0", "0.00E+00"), "0.00E+00");
    assert_eq!(formatted("1", "0.00E+00"), "1.00E+00");
    // Rounding that carries moves to the next exponent.
    assert_eq!(formatted("9.999", "0.00E+00"), "1.00E+01");
    assert_eq!(formatted("0.0009999", "0.0E+00"), "1.0E-03");
    // E- shows a sign only for negative exponents.
    assert_eq!(formatted("12345", "0.0E-0"), "1.2E4");
    assert_eq!(formatted("0.012345", "0.0E-0"), "1.2E-2");
    assert_eq!(formatted("12345", "0E+0"), "1E+4");
    assert_eq!(formatted("1.5*10^100", "0.0E+00"), "1.5E+100");
    // Several integer placeholders give engineering notation.
    assert_eq!(formatted("12345", "##0.0E+0"), "12.3E+3");
    assert_eq!(formatted("1234567", "##0.0E+0"), "1.2E+6");
}

#[test]
fn text_keeps_literal_prefixes_suffixes_and_quoted_text() {
    assert_eq!(formatted("1234.567", "$#,##0.00"), "$1,234.57");
    assert_eq!(formatted("-1234.567", "$#,##0.00"), "-$1,234.57");
    assert_eq!(formatted("12.34", "0.0\" kg\""), "12.3 kg");
    assert_eq!(formatted("12.34", "\"Total: \"0.00"), "Total: 12.34");
    assert_eq!(formatted("5", "0 \"m\""), "5 m");
    assert_eq!(formatted("5", "0\\m"), "5m");
    assert_eq!(formatted("1234.5", "€ #,##0.00"), "€ 1,234.50");
    assert_eq!(formatted("5551234567", "(000) 000-0000"), "(555) 123-4567");
    assert_eq!(formatted("123456789", "000-00-0000"), "123-45-6789");
    // Quoted format characters are plain text.
    assert_eq!(formatted("5", "0\"%\""), "5%");
    assert_eq!(formatted("5", "0\"d\""), "5d");
    assert_eq!(formatted("5", "\"#\"0"), "#5");
}

#[test]
fn text_picks_a_section_by_sign() {
    assert_eq!(formatted("1234.567", "#,##0.00;(#,##0.00)"), "1,234.57");
    assert_eq!(formatted("-1234.567", "#,##0.00;(#,##0.00)"), "(1,234.57)");
    assert_eq!(formatted("0", "#,##0.00;(#,##0.00)"), "0.00");
    assert_eq!(formatted("5", "0.0;-0.0;\"zero\""), "5.0");
    assert_eq!(formatted("-5", "0.0;-0.0;\"zero\""), "-5.0");
    assert_eq!(formatted("0", "0.0;-0.0;\"zero\""), "zero");
    // A semicolon inside quotes does not split the format.
    assert_eq!(formatted("5", "0\";\""), "5;");
}

#[test]
fn text_drops_the_unit() {
    assert_eq!(formatted("5m", "0.00"), "5.00");
    assert_eq!(formatted("1234.5km", "#,##0.0"), "1,234.5");
    assert_eq!(formatted("$1234.5", "$#,##0.00"), "$1,234.50");
    assert_eq!(formatted("100mi / 3hr", "0.0"), "33.3");
    assert_eq!(text("=TEXT(5km, \"0.0\") & \" km\""), "5.0 km");
    let sheet = sheet();
    assert_eq!(text_with(&sheet, "=TEXT(B1, \"0.0\")"), "5.0");
    assert_eq!(text_with(&sheet, "=TEXT(A3, \"0.0\")"), "0.0");
    // Text passes through unchanged, as in Excel.
    assert_eq!(text_with(&sheet, "=TEXT(A1, \"0.0\")"), "a");
}

#[test]
fn text_formats_dates_from_serial_days() {
    // 45292 is Monday 2024-01-01; 45000 is Wednesday 2023-03-15.
    assert_eq!(formatted("45292", "yyyy-mm-dd"), "2024-01-01");
    assert_eq!(formatted("45292", "m/d/yyyy"), "1/1/2024");
    assert_eq!(formatted("45292", "mm/dd/yy"), "01/01/24");
    assert_eq!(
        formatted("45292", "dddd, mmmm d, yyyy"),
        "Monday, January 1, 2024"
    );
    assert_eq!(formatted("45292", "ddd mmm dd yy"), "Mon Jan 01 24");
    assert_eq!(formatted("45000", "d mmm yyyy"), "15 Mar 2023");
    assert_eq!(formatted("45000", "dddd"), "Wednesday");
    assert_eq!(formatted("45000", "mmmm"), "March");
    assert_eq!(formatted("45000", "mmmmm"), "M");
    assert_eq!(formatted("45000", "YYYY-MM-DD"), "2023-03-15");
    assert_eq!(formatted("45657", "yyyy-mm-dd"), "2024-12-31");
    assert_eq!(formatted("45351", "d mmmm yyyy"), "29 February 2024");
    assert_eq!(formatted("45000", "\"Day \"d"), "Day 15");
    assert_eq!(formatted("2958465", "yyyy-mm-dd"), "9999-12-31");
}

#[test]
fn text_reproduces_the_1900_date_system() {
    assert_eq!(formatted("1", "yyyy-mm-dd"), "1900-01-01");
    assert_eq!(formatted("1", "dddd"), "Sunday");
    assert_eq!(formatted("59", "yyyy-mm-dd"), "1900-02-28");
    // Excel's leap-year bug: serial 60 is the non-existent 1900-02-29.
    assert_eq!(formatted("60", "yyyy-mm-dd"), "1900-02-29");
    assert_eq!(formatted("60", "dddd"), "Wednesday");
    assert_eq!(formatted("61", "yyyy-mm-dd"), "1900-03-01");
    assert_eq!(formatted("61", "dddd"), "Thursday");
    assert_eq!(formatted("0", "yyyy-mm-dd"), "1900-01-00");
}

#[test]
fn text_formats_times() {
    assert_eq!(
        formatted("45292.75", "yyyy-mm-dd hh:mm:ss"),
        "2024-01-01 18:00:00"
    );
    assert_eq!(formatted("45292.75", "h:mm AM/PM"), "6:00 PM");
    assert_eq!(formatted("45292.25", "hh:mm am/pm"), "06:00 am");
    assert_eq!(formatted("0.5", "hh:mm"), "12:00");
    assert_eq!(formatted("0.5", "h AM/PM"), "12 PM");
    assert_eq!(formatted("0", "h AM/PM"), "12 AM");
    assert_eq!(formatted("0.75", "h A/P"), "6 P");
    assert_eq!(formatted("0.503587963", "h:mm:ss"), "12:05:10");
    assert_eq!(formatted("0.503587963", "h:m:s"), "12:5:10");
    assert_eq!(formatted("0.503587963", "mm:ss"), "05:10");
    assert_eq!(formatted("0.503587963", "hh\"h \"mm\"m\""), "12h 05m");
    // m is the month unless it sits next to hours or seconds.
    assert_eq!(formatted("45000.5", "m/d h:mm"), "3/15 12:00");
    assert_eq!(formatted("45000.5", "mm"), "03");
    // Seconds are rounded, carrying into the next day when needed.
    assert_eq!(
        formatted("45000.999999", "yyyy-mm-dd hh:mm:ss"),
        "2023-03-16 00:00:00"
    );
}

#[test]
fn text_rejects_bad_dates_and_unsupported_formats() {
    assert!(invalid("=TEXT(-1, \"yyyy-mm-dd\")").contains("yyyy-mm-dd"));
    assert!(invalid("=TEXT(2958466, \"yyyy\")").contains("not a date serial"));

    for format in [
        "# ?/?",
        "[Red]0.00",
        "[<=9999999]###-####;(###) ###-####",
        "[h]:mm",
        "0.00 units",
        "0.0.0",
        "0E+",
        "_(0.00_)",
        "0*-",
        "@",
        "ss.00",
        "yyyy;yyyy",
        "0;0;0;0",
        "hhh",
        "mmmmmm",
        "yyyy-qq",
        "0\\",
    ] {
        let message = invalid(&format!("=TEXT(12.5, \"{}\")", format));
        assert!(
            message.contains(format),
            "error for {} should name the format: {}",
            format,
            message
        );
    }
    // An unclosed quote: the format text is `0"kg`.
    assert!(invalid("=TEXT(12.5, \"0\"\"kg\")").contains("not closed"));
    assert!(invalid("=TEXT(1)").contains("exactly 2 arguments"));
    assert_eq!(
        eval("=TEXT(1, \"[Red]0\")").unwrap_err().excel_code(),
        "#VALUE!"
    );
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

#[test]
fn every_text_function_is_registered_with_a_complete_spec() {
    use unicel_lib::core::formula::{Category, FunctionRegistry};
    let registry = FunctionRegistry::standard();
    for name in [
        "CONCATENATE",
        "CONCAT",
        "TEXTJOIN",
        "LEFT",
        "RIGHT",
        "MID",
        "LEN",
        "UPPER",
        "LOWER",
        "PROPER",
        "TRIM",
        "SUBSTITUTE",
        "REPLACE",
        "FIND",
        "SEARCH",
        "REPT",
        "EXACT",
        "TEXT",
        "VALUE",
        "T",
        "CHAR",
        "CODE",
    ] {
        let spec = registry
            .get(name)
            .unwrap_or_else(|| panic!("{} is not registered", name))
            .spec();
        assert_eq!(spec.name, name);
        assert_eq!(spec.category, Category::Text, "{}", name);
        assert!(spec.signature.starts_with(name), "{}", name);
        assert!(
            !spec.summary.is_empty() && !spec.units.is_empty(),
            "{}",
            name
        );
    }
}

/// Found by opening an export in Microsoft Excel: a REPLACE count beyond
/// the longest text a cell can hold is an error there.
#[test]
fn replace_refuses_a_count_beyond_the_text_limit() {
    let sheet = unicel_lib::core::table::Sheet::new();
    assert!(sheet
        .evaluate_formula("=REPLACE(\"0.05\", 3, 45000, \"1\")")
        .is_err());
    assert!(sheet
        .evaluate_formula("=REPLACE(\"0.05\", 3, 32767, \"1\")")
        .is_ok());
}
