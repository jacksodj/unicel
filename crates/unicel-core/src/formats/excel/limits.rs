//! What Excel accepts in a formula: how many arguments each function takes
//! and the size limits of a formula. Excel refuses to load a formula outside
//! these (it offers to "repair" the workbook by removing it), where Unicel
//! and other spreadsheet applications may be more lenient, so the export
//! checks every formula against them and writes the value instead.

use super::translate::XExpr;

const MANY: usize = 255;

/// The fewest and most arguments Excel accepts for a function, or `None`
/// for a name this table does not know.
pub fn excel_arity(name: &str) -> Option<(usize, usize)> {
    Some(match name {
        "FALSE" | "TRUE" | "NA" | "NOW" | "TODAY" | "PI" | "RAND" => (0, 0),
        "ROW" | "COLUMN" => (0, 1),
        "ABS" | "ACOS" | "ASIN" | "ATAN" | "COS" | "SIN" | "TAN" | "DEGREES" | "RADIANS"
        | "EXP" | "LN" | "LOG10" | "SQRT" | "SIGN" | "INT" | "EVEN" | "ODD" | "FACT" | "NOT"
        | "CHAR" | "CODE" | "LEN" | "LOWER" | "UPPER" | "PROPER" | "TRIM" | "VALUE" | "N" | "T"
        | "DAY" | "MONTH" | "YEAR" | "HOUR" | "MINUTE" | "SECOND" | "ISBLANK" | "ISERR"
        | "ISERROR" | "ISEVEN" | "ISODD" | "ISLOGICAL" | "ISNA" | "ISNUMBER" | "ISTEXT"
        | "ROWS" | "COLUMNS" | "COUNTBLANK" => (1, 1),
        "LOG" | "TRUNC" | "LEFT" | "RIGHT" | "WEEKDAY" => (1, 2),
        "ATAN2" | "CEILING" | "FLOOR" | "COMBIN" | "CORREL" | "INTERCEPT" | "SLOPE" | "COUNTIF"
        | "EDATE" | "EOMONTH" | "EXACT" | "IFERROR" | "IFNA" | "LARGE" | "SMALL" | "MOD"
        | "MROUND" | "PERCENTILE" | "QUARTILE" | "POWER" | "QUOTIENT" | "RANDBETWEEN" | "REPT"
        | "ROUND" | "ROUNDUP" | "ROUNDDOWN" | "TEXT" | "DAYS" => (2, 2),
        "IF" | "AVERAGEIF" | "SUMIF" | "FIND" | "SEARCH" | "MATCH" | "RANK" => (2, 3),
        "INDEX" => (2, 4),
        "DATE" | "TIME" | "MID" | "FORECAST" | "SLN" | "DATEDIF" | "CONVERT" => (3, 3),
        "SUBSTITUTE" | "HLOOKUP" | "VLOOKUP" => (3, 4),
        "FV" | "PV" | "PMT" | "NPER" => (3, 5),
        "XLOOKUP" => (3, 6),
        "REPLACE" => (4, 4),
        "IPMT" | "PPMT" => (4, 6),
        "RATE" => (3, 6),
        "IRR" => (1, 2),
        "AND" | "OR" | "XOR" | "AVERAGE" | "CONCAT" | "CONCATENATE" | "COUNT" | "COUNTA"
        | "GCD" | "LCM" | "GEOMEAN" | "MAX" | "MIN" | "MEDIAN" | "MODE" | "PRODUCT" | "STDEV"
        | "STDEV.P" | "VAR" | "VAR.P" | "SUM" | "SUMPRODUCT" | "SUMSQ" => (1, MANY),
        "CHOOSE" | "NPV" | "COUNTIFS" | "IFS" => (2, MANY),
        "AVERAGEIFS" | "SUMIFS" | "MAXIFS" | "MINIFS" | "TEXTJOIN" | "SWITCH" => (3, MANY),
        _ => return None,
    })
}

/// Whether Excel needs the argument count to be even (`Some(true)`) or odd.
fn parity(name: &str) -> Option<bool> {
    match name {
        "IFS" | "COUNTIFS" => Some(true),
        "AVERAGEIFS" | "SUMIFS" | "MAXIFS" | "MINIFS" => Some(false),
        _ => None,
    }
}

/// Why Excel would refuse this formula, if it would.
pub fn excel_rejects(formula: &XExpr) -> Option<String> {
    // Excel's limits: 8,192 characters, 64 levels of nested functions.
    if formula.to_string().chars().count() > 8192 {
        return Some("the formula is longer than Excel allows".to_string());
    }
    check(formula, 0)
}

fn check(expr: &XExpr, depth: usize) -> Option<String> {
    match expr {
        XExpr::Number(_) | XExpr::Bool(_) | XExpr::Ref(_) | XExpr::Range(..) | XExpr::Name(_) => {
            None
        }
        // A text literal inside a formula is limited to 255 characters.
        XExpr::Text(text) => (text.chars().count() > 255)
            .then(|| "a text in the formula is longer than Excel allows in a formula".to_string()),
        XExpr::Binary(_, left, right) => check(left, depth).or_else(|| check(right, depth)),
        XExpr::Negate(inner) => check(inner, depth),
        XExpr::Call(name, args) => {
            if depth >= 64 {
                return Some("functions are nested deeper than Excel allows".to_string());
            }
            let Some((fewest, most)) = excel_arity(name) else {
                return Some(format!("{name} is not a function Excel is known to accept"));
            };
            let count = args.len();
            if count < fewest || count > most {
                return Some(format!(
                    "Excel does not accept {name} with {count} argument{}",
                    if count == 1 { "" } else { "s" }
                ));
            }
            if parity(name).is_some_and(|even| (count % 2 == 0) != even) {
                return Some(format!(
                    "Excel does not accept {name} with {count} arguments"
                ));
            }
            args.iter().find_map(|arg| check(arg, depth + 1))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, args: usize) -> XExpr {
        XExpr::Call(name.to_string(), vec![XExpr::Number(1.0); args])
    }

    #[test]
    fn argument_counts_excel_refuses_are_reported() {
        for (name, args) in [
            ("SUM", 0),
            ("COUNT", 0),
            ("COUNTA", 0),
            ("ROUND", 1),
            ("IF", 1),
            ("PI", 1),
            ("IFS", 3),
            ("SUMIFS", 4),
            ("SUM", 256),
        ] {
            assert!(excel_rejects(&call(name, args)).is_some(), "{name}/{args}");
        }
        for (name, args) in [
            ("SUM", 1),
            ("ROUND", 2),
            ("IF", 2),
            ("IFS", 4),
            ("SUMIFS", 5),
        ] {
            assert_eq!(excel_rejects(&call(name, args)), None, "{name}/{args}");
        }
    }

    #[test]
    fn nested_calls_and_long_text_are_checked() {
        let inner = XExpr::Call("ABS".to_string(), vec![call("SUM", 0)]);
        assert!(excel_rejects(&inner).is_some());
        let long = XExpr::Call("LEN".to_string(), vec![XExpr::Text("x".repeat(256))]);
        assert!(excel_rejects(&long).is_some());
        assert!(excel_rejects(&call("NOSUCHFUNCTION", 1)).is_some());
    }
}
