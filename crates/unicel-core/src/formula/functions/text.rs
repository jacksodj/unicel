//! Text functions.
//!
//! Positions and lengths count Unicode scalar values (`char`s), never bytes,
//! and are 1-based as in Excel. A numeric argument used as text reads the way
//! the value displays: a bare number, or `number unit` when it has a unit.
//! A reference to a blank cell reads as empty text.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::context::{CellContent, Grid};
use crate::core::formula::value::{boolean_text, EvalError, EvalResult};
use crate::core::units::{parse_unit, BaseDimension, Unit};

/// Longest text a function may build, as in Excel.
const MAX_TEXT_CHARS: usize = 32_767;

const TEXT_RESULT: &str =
    "Text. A numeric argument is read as displayed, with its unit (5 m reads \"5 m\").";
const COUNT_ARG: &str =
    "Text. Counts and positions must be dimensionless whole numbers; a numeric text argument is read with its unit.";
const POSITION_RESULT: &str =
    "Dimensionless position (1-based, counted in characters). The start position must be a dimensionless whole number.";

pub(super) fn register(registry: &mut FunctionRegistry) {
    let spec = |name, arity, signature, summary, units| FunctionSpec {
        name,
        aliases: &[],
        arity,
        category: Category::Text,
        signature,
        summary,
        units,
        excel: ExcelExport::Native,
    };

    registry.builtin(
        spec(
            "CONCATENATE",
            Arity::AtLeast(1),
            "CONCATENATE(text1, [text2], ...)",
            "Joins single values into one text.",
            TEXT_RESULT,
        ),
        concatenate,
    );
    registry.builtin(
        spec(
            "CONCAT",
            Arity::AtLeast(1),
            "CONCAT(text1, [text2], ...)",
            "Joins values and the cells of ranges (row by row) into one text.",
            TEXT_RESULT,
        ),
        concat,
    );
    registry.builtin(
        spec(
            "TEXTJOIN",
            Arity::AtLeast(3),
            "TEXTJOIN(delimiter, ignore_empty, text1, [text2], ...)",
            "Joins values and range cells with a delimiter, optionally skipping empty ones.",
            "Text. Joined numbers are read as displayed, with their unit; ignore_empty is a condition (non-zero is true).",
        ),
        textjoin,
    );
    registry.builtin(
        spec(
            "LEFT",
            Arity::Between(1, 2),
            "LEFT(text, [num_chars])",
            "Returns the first characters of a text (one by default).",
            COUNT_ARG,
        ),
        left,
    );
    registry.builtin(
        spec(
            "RIGHT",
            Arity::Between(1, 2),
            "RIGHT(text, [num_chars])",
            "Returns the last characters of a text (one by default).",
            COUNT_ARG,
        ),
        right,
    );
    registry.builtin(
        spec(
            "MID",
            Arity::Exact(3),
            "MID(text, start_num, num_chars)",
            "Returns characters from the middle of a text, starting at a 1-based position.",
            COUNT_ARG,
        ),
        mid,
    );
    registry.builtin(
        spec(
            "LEN",
            Arity::Exact(1),
            "LEN(text)",
            "Returns the number of characters in a text.",
            "Dimensionless count. A number is measured as displayed, unit included (LEN(5m) is 3).",
        ),
        len,
    );
    registry.builtin(
        spec(
            "UPPER",
            Arity::Exact(1),
            "UPPER(text)",
            "Converts a text to upper case.",
            TEXT_RESULT,
        ),
        |scope, args| Ok(EvalResult::text(text_arg(scope, &args[0])?.to_uppercase())),
    );
    registry.builtin(
        spec(
            "LOWER",
            Arity::Exact(1),
            "LOWER(text)",
            "Converts a text to lower case.",
            TEXT_RESULT,
        ),
        |scope, args| Ok(EvalResult::text(text_arg(scope, &args[0])?.to_lowercase())),
    );
    registry.builtin(
        spec(
            "PROPER",
            Arity::Exact(1),
            "PROPER(text)",
            "Capitalises the first letter of each word and lower-cases the rest.",
            TEXT_RESULT,
        ),
        |scope, args| Ok(EvalResult::text(proper(&text_arg(scope, &args[0])?))),
    );
    registry.builtin(
        spec(
            "TRIM",
            Arity::Exact(1),
            "TRIM(text)",
            "Removes leading and trailing spaces and collapses inner runs of spaces to one.",
            TEXT_RESULT,
        ),
        |scope, args| Ok(EvalResult::text(trim(&text_arg(scope, &args[0])?))),
    );
    registry.builtin(
        spec(
            "SUBSTITUTE",
            Arity::Between(3, 4),
            "SUBSTITUTE(text, old_text, new_text, [instance_num])",
            "Replaces occurrences of old_text with new_text (case-sensitive), all of them or only the given one.",
            "Text. instance_num must be a dimensionless whole number; numeric text arguments are read with their unit.",
        ),
        substitute,
    );
    registry.builtin(
        spec(
            "REPLACE",
            Arity::Exact(4),
            "REPLACE(old_text, start_num, num_chars, new_text)",
            "Replaces num_chars characters starting at a 1-based position with new_text.",
            COUNT_ARG,
        ),
        replace,
    );
    registry.builtin(
        spec(
            "FIND",
            Arity::Between(2, 3),
            "FIND(find_text, within_text, [start_num])",
            "Returns the position of one text inside another (case-sensitive, no wildcards).",
            POSITION_RESULT,
        ),
        find,
    );
    registry.builtin(
        spec(
            "SEARCH",
            Arity::Between(2, 3),
            "SEARCH(find_text, within_text, [start_num])",
            "Returns the position of one text inside another, ignoring case; * and ? are wildcards and ~ escapes them.",
            POSITION_RESULT,
        ),
        search,
    );
    registry.builtin(
        spec(
            "REPT",
            Arity::Exact(2),
            "REPT(text, number_times)",
            "Repeats a text a number of times (at most 32,767 characters in total).",
            COUNT_ARG,
        ),
        rept,
    );
    registry.builtin(
        spec(
            "EXACT",
            Arity::Exact(2),
            "EXACT(text1, text2)",
            "True when two texts are identical, including case.",
            "A boolean (TRUE or FALSE), with no unit. Numbers are compared as displayed, unit included; TRUE and FALSE as the texts TRUE and FALSE.",
        ),
        |scope, args| {
            Ok(EvalResult::boolean(
                text_arg(scope, &args[0])? == text_arg(scope, &args[1])?,
            ))
        },
    );
    registry.builtin(
        spec(
            "TEXT",
            Arity::Exact(2),
            "TEXT(value, format_text)",
            "Formats a number as text with an Excel format code such as \"#,##0.00\", \"0.0%\", \"0.00E+00\" or \"yyyy-mm-dd\".",
            "Text. Only the number is formatted and the unit is dropped; value & \" \" & UNIT(value) re-attaches it. Date codes read the number as an Excel serial day.",
        ),
        text,
    );
    registry.builtin(
        spec(
            "VALUE",
            Arity::Exact(1),
            "VALUE(text)",
            "Converts text to a number, reading a unit when the text has one (\"5 m\", \"$15\", \"15%\", \"50 mi/hr\").",
            "The unit written in the text; dimensionless when there is none. \"15%\" is 0.15 with the percent unit. A numeric argument is returned unchanged, unit included.",
        ),
        value,
    );
    registry.builtin(
        spec(
            "T",
            Arity::Exact(1),
            "T(value)",
            "Returns the value when it is text, and empty text otherwise.",
            "Text. A number gives empty text whatever its unit.",
        ),
        t,
    );
    registry.builtin(
        spec(
            "CHAR",
            Arity::Exact(1),
            "CHAR(number)",
            "Returns the character with the given code (1 to 255).",
            "Text. The code must be a dimensionless whole number.",
        ),
        char_fn,
    );
    registry.builtin(
        spec(
            "CODE",
            Arity::Exact(1),
            "CODE(text)",
            "Returns the code point of the first character of a text.",
            "Dimensionless code. A number is read as displayed, so CODE(5m) is the code of \"5\".",
        ),
        code,
    );
}

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

fn invalid(message: String) -> EvalError {
    EvalError::InvalidOperation(message)
}

/// One argument as text. A reference to a blank cell is empty text, as in
/// Excel; numbers read as displayed.
fn text_arg(scope: &CallScope<'_>, expr: &Expr) -> Result<String, EvalError> {
    if scope.is_blank(expr)? {
        return Ok(String::new());
    }
    scope.text(expr)
}

/// A count or length: a dimensionless whole number that is not negative.
fn count_arg(scope: &CallScope<'_>, expr: &Expr, what: &str) -> Result<usize, EvalError> {
    let count = scope.integer(expr, what)?;
    usize::try_from(count).map_err(|_| {
        invalid(format!(
            "{} {} must not be negative, got: {}",
            scope.name(),
            what,
            count
        ))
    })
}

/// A 1-based position, returned 0-based.
fn position_arg(scope: &CallScope<'_>, expr: &Expr, what: &str) -> Result<usize, EvalError> {
    let position = scope.integer(expr, what)?;
    if position < 1 {
        return Err(invalid(format!(
            "{} {} must be at least 1, got: {}",
            scope.name(),
            what,
            position
        )));
    }
    Ok(usize::try_from(position - 1).unwrap_or(usize::MAX))
}

/// The text pieces the arguments stand for: one per value or range cell,
/// in order. Only the cells that hold something are listed, as
/// `(argument, position in its grid, text)`; every other position is a
/// blank cell, which stands for no text. A range cell holding an error
/// fails the call. Also returns the grids, whose sizes say how many
/// positions there are in all.
fn pieces(scope: &CallScope<'_>, args: &[Expr]) -> Result<(Vec<Grid>, Vec<JoinPiece>), EvalError> {
    let grids = scope.grids(args)?;
    let mut pieces = Vec::new();
    for (arg, grid) in grids.iter().enumerate() {
        for (position, content) in grid.entries() {
            let text = match content {
                CellContent::Missing | CellContent::Empty => continue,
                CellContent::Error(message) => {
                    return Err(invalid(format!(
                        "{} cannot join a cell with an error: {}",
                        scope.name(),
                        message
                    )))
                }
                other => match other.as_value() {
                    Some(value) => value.to_display_text(),
                    None => continue,
                },
            };
            pieces.push(JoinPiece {
                arg,
                position,
                text,
            });
        }
    }
    Ok((grids, pieces))
}

/// The text of one cell that holds something (see [`pieces`]).
struct JoinPiece {
    arg: usize,
    position: usize,
    text: String,
}

fn check_length(scope: &CallScope<'_>, chars: usize) -> Result<(), EvalError> {
    if chars > MAX_TEXT_CHARS {
        return Err(invalid(format!(
            "{} result would be longer than {} characters",
            scope.name(),
            MAX_TEXT_CHARS
        )));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Joining
// ---------------------------------------------------------------------------

fn concatenate(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let mut joined = String::new();
    for arg in args {
        if matches!(arg, Expr::Range { .. }) {
            return Err(invalid(
                "CONCATENATE takes single values; use CONCAT to join a range".to_string(),
            ));
        }
        joined.push_str(&text_arg(scope, arg)?);
    }
    check_length(scope, joined.chars().count())?;
    Ok(EvalResult::text(joined))
}

fn concat(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (_, pieces) = pieces(scope, args)?;
    let joined: String = pieces.iter().map(|piece| piece.text.as_str()).collect();
    check_length(scope, joined.chars().count())?;
    Ok(EvalResult::text(joined))
}

fn textjoin(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let delimiter = text_arg(scope, &args[0])?;
    let ignore_empty = scope.eval(&args[1])?.is_truthy("TEXTJOIN ignore_empty")?;
    let (grids, pieces) = pieces(scope, &args[2..])?;
    if ignore_empty || delimiter.is_empty() {
        // Blank cells add nothing: with ignore_empty they are dropped, and
        // with no delimiter an empty part joins as nothing.
        let parts: Vec<&str> = pieces
            .iter()
            .map(|piece| piece.text.as_str())
            .filter(|part| !(ignore_empty && part.is_empty()))
            .collect();
        let joined = parts.join(&delimiter);
        check_length(scope, joined.chars().count())?;
        return Ok(EvalResult::text(joined));
    }

    // Every position is a part, blank or not, and adjacent parts are
    // separated by the delimiter. Check the length arithmetically before
    // building anything, so a huge range fails at once.
    let parts = grids
        .iter()
        .map(Grid::len)
        .fold(0usize, usize::saturating_add);
    let text_chars = pieces
        .iter()
        .map(|piece| piece.text.chars().count())
        .fold(0usize, usize::saturating_add);
    let length = parts
        .saturating_sub(1)
        .saturating_mul(delimiter.chars().count())
        .saturating_add(text_chars);
    check_length(scope, length)?;

    // Within the limit, so there are at most about MAX_TEXT_CHARS parts.
    let mut joined = String::new();
    let mut next = pieces.iter().peekable();
    let mut first = true;
    for (arg, grid) in grids.iter().enumerate() {
        for position in 0..grid.len() {
            if !first {
                joined.push_str(&delimiter);
            }
            first = false;
            if let Some(piece) = next.next_if(|p| (p.arg, p.position) == (arg, position)) {
                joined.push_str(&piece.text);
            }
        }
    }
    Ok(EvalResult::text(joined))
}

// ---------------------------------------------------------------------------
// Slicing and measuring
// ---------------------------------------------------------------------------

fn left(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let text = text_arg(scope, &args[0])?;
    let count = match args.get(1) {
        Some(arg) => count_arg(scope, arg, "num_chars")?,
        None => 1,
    };
    Ok(EvalResult::text(text.chars().take(count).collect()))
}

fn right(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let text = text_arg(scope, &args[0])?;
    let count = match args.get(1) {
        Some(arg) => count_arg(scope, arg, "num_chars")?,
        None => 1,
    };
    let skip = text.chars().count().saturating_sub(count);
    Ok(EvalResult::text(text.chars().skip(skip).collect()))
}

fn mid(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let text = text_arg(scope, &args[0])?;
    let start = position_arg(scope, &args[1], "start_num")?;
    let count = count_arg(scope, &args[2], "num_chars")?;
    Ok(EvalResult::text(
        text.chars().skip(start).take(count).collect(),
    ))
}

fn len(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let text = text_arg(scope, &args[0])?;
    Ok(EvalResult::scalar(text.chars().count() as f64))
}

// ---------------------------------------------------------------------------
// Case and spacing
// ---------------------------------------------------------------------------

/// Upper-case every letter that follows a non-letter, lower-case the rest.
fn proper(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut after_letter = false;
    for c in text.chars() {
        if after_letter {
            result.extend(c.to_lowercase());
        } else {
            result.extend(c.to_uppercase());
        }
        after_letter = c.is_alphabetic();
    }
    result
}

/// Excel's TRIM: only the space character counts, not tabs or line breaks.
fn trim(text: &str) -> String {
    text.split(' ')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------------------
// Replacing
// ---------------------------------------------------------------------------

fn substitute(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let text = text_arg(scope, &args[0])?;
    let old = text_arg(scope, &args[1])?;
    let new = text_arg(scope, &args[2])?;
    let instance = match args.get(3) {
        Some(arg) => Some(position_arg(scope, arg, "instance_num")?),
        None => None,
    };
    if old.is_empty() {
        return Ok(EvalResult::text(text));
    }

    let result = match instance {
        None => text.replace(&old, &new),
        Some(index) => match text.match_indices(&old).nth(index) {
            Some((at, _)) => format!("{}{}{}", &text[..at], new, &text[at + old.len()..]),
            None => text,
        },
    };
    check_length(scope, result.chars().count())?;
    Ok(EvalResult::text(result))
}

fn replace(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let text = text_arg(scope, &args[0])?;
    let start = position_arg(scope, &args[1], "start_num")?;
    let count = count_arg(scope, &args[2], "num_chars")?;
    let new = text_arg(scope, &args[3])?;
    // Excel refuses a count beyond the longest text a cell can hold
    // (found by opening an export in Excel: #VALUE!).
    if count > 32_767 {
        return Err(invalid(format!(
            "REPLACE num_chars {count} is more than the 32767 characters a text can hold"
        )));
    }

    let mut result: String = text.chars().take(start).collect();
    result.push_str(&new);
    result.extend(text.chars().skip(start.saturating_add(count)));
    check_length(scope, result.chars().count())?;
    Ok(EvalResult::text(result))
}

// ---------------------------------------------------------------------------
// Searching
// ---------------------------------------------------------------------------

/// The optional start position of FIND and SEARCH, 0-based. It may point at
/// most one past the last character (where only empty text can be found).
fn start_arg(
    scope: &CallScope<'_>,
    arg: Option<&Expr>,
    within_len: usize,
) -> Result<usize, EvalError> {
    let Some(arg) = arg else {
        return Ok(0);
    };
    let start = position_arg(scope, arg, "start_num")?;
    if start > within_len {
        return Err(invalid(format!(
            "{} start_num {} is past the end of the text ({} characters)",
            scope.name(),
            start.saturating_add(1),
            within_len
        )));
    }
    Ok(start)
}

fn not_found(scope: &CallScope<'_>, needle: &str, within: &str) -> EvalError {
    invalid(format!(
        "{} did not find \"{}\" in \"{}\"",
        scope.name(),
        needle,
        within
    ))
}

fn find(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let needle_text = text_arg(scope, &args[0])?;
    let within_text = text_arg(scope, &args[1])?;
    let needle: Vec<char> = needle_text.chars().collect();
    let within: Vec<char> = within_text.chars().collect();
    let start = start_arg(scope, args.get(2), within.len())?;

    (start..=within.len())
        .find(|&at| within[at..].starts_with(&needle))
        .map(|at| EvalResult::scalar((at + 1) as f64))
        .ok_or_else(|| not_found(scope, &needle_text, &within_text))
}

/// One element of a SEARCH pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Wild {
    /// A character to match, ignoring case.
    Literal(char),
    /// `?`: any one character.
    One,
    /// `*`: any run of characters, including none.
    Many,
}

/// Parse a SEARCH pattern. `~*`, `~?` and `~~` are the literal characters; a
/// `~` before anything else stands for itself.
fn wildcard_pattern(pattern: &str) -> Vec<Wild> {
    let mut parsed = Vec::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        parsed.push(match c {
            '~' => match chars.peek() {
                Some(&next) if matches!(next, '*' | '?' | '~') => {
                    chars.next();
                    Wild::Literal(next)
                }
                _ => Wild::Literal('~'),
            },
            '?' => Wild::One,
            '*' => Wild::Many,
            other => Wild::Literal(other),
        });
    }
    parsed
}

fn same_ignoring_case(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}

/// Whether a wildcard-free run of the pattern matches the start of `text`.
fn run_matches(run: &[Wild], text: &[char]) -> bool {
    run.len() <= text.len()
        && run.iter().zip(text).all(|(wild, &c)| match *wild {
            Wild::Literal(expected) => same_ignoring_case(expected, c),
            Wild::One | Wild::Many => true,
        })
}

/// Whether the pattern matches some prefix of `text`. Each run after a `*`
/// is placed at the earliest position it fits, which is enough when only a
/// prefix has to match.
fn pattern_matches_at(pattern: &[Wild], text: &[char]) -> bool {
    let mut runs = pattern.split(|wild| *wild == Wild::Many);
    let Some(first) = runs.next() else {
        return true;
    };
    if !run_matches(first, text) {
        return false;
    }
    let mut at = first.len();
    for run in runs {
        match (at..=text.len()).find(|&from| run_matches(run, &text[from..])) {
            Some(from) => at = from + run.len(),
            None => return false,
        }
    }
    true
}

fn search(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let needle_text = text_arg(scope, &args[0])?;
    let within_text = text_arg(scope, &args[1])?;
    let pattern = wildcard_pattern(&needle_text);
    let within: Vec<char> = within_text.chars().collect();
    let start = start_arg(scope, args.get(2), within.len())?;

    (start..=within.len())
        .find(|&at| pattern_matches_at(&pattern, &within[at..]))
        .map(|at| EvalResult::scalar((at + 1) as f64))
        .ok_or_else(|| not_found(scope, &needle_text, &within_text))
}

// ---------------------------------------------------------------------------
// Small functions
// ---------------------------------------------------------------------------

fn rept(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let text = text_arg(scope, &args[0])?;
    let times = count_arg(scope, &args[1], "number_times")?;
    check_length(scope, text.chars().count().saturating_mul(times))?;
    Ok(EvalResult::text(text.repeat(times)))
}

fn t(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    if scope.is_blank(&args[0])? {
        return Ok(EvalResult::text(String::new()));
    }
    let value = scope.eval(&args[0])?;
    Ok(if value.is_text() {
        value
    } else {
        EvalResult::text(String::new())
    })
}

fn char_fn(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let code = scope.integer(&args[0], "CHAR number")?;
    u8::try_from(code)
        .ok()
        .filter(|&byte| byte != 0)
        .map(|byte| EvalResult::text(char::from(byte).to_string()))
        .ok_or_else(|| {
            invalid(format!(
                "CHAR number must be between 1 and 255, got: {}",
                code
            ))
        })
}

fn code(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    text_arg(scope, &args[0])?
        .chars()
        .next()
        .map(|c| EvalResult::scalar(f64::from(u32::from(c))))
        .ok_or_else(|| invalid("CODE requires text with at least one character".to_string()))
}

// ---------------------------------------------------------------------------
// VALUE
// ---------------------------------------------------------------------------

fn value(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    if scope.is_blank(&args[0])? {
        // Excel reads a blank cell as zero.
        return Ok(EvalResult::scalar(0.0));
    }
    let argument = scope.eval(&args[0])?;
    let Some(text) = argument.as_text() else {
        return Ok(argument);
    };
    let cannot_read = || invalid(format!("VALUE cannot read \"{}\" as a number", text));

    let mut rest = text.trim();
    // Sign and currency symbol, in either order: -$15 or $-15.
    let mut negative = false;
    let mut currency = false;
    let mut signed = false;
    loop {
        if let Some(after) = rest.strip_prefix('$').filter(|_| !currency) {
            currency = true;
            rest = after;
        } else if let Some(after) = rest.strip_prefix('-').filter(|_| !signed) {
            signed = true;
            negative = true;
            rest = after;
        } else if let Some(after) = rest.strip_prefix('+').filter(|_| !signed) {
            signed = true;
            rest = after;
        } else {
            break;
        }
    }

    let (magnitude, suffix) = split_number(rest).ok_or_else(cannot_read)?;
    let number = if negative { -magnitude } else { magnitude };
    let suffix = suffix.trim();

    if currency {
        // "$15" is dollars; "$15/hr" is dollars per hour.
        let unit_text = match suffix {
            "" => "$".to_string(),
            rate if rate.starts_with('/') => format!("${}", rate),
            _ => return Err(cannot_read()),
        };
        let unit = parse_unit(&unit_text, scope.library()).map_err(|_| cannot_read())?;
        return Ok(EvalResult::new(number, unit));
    }
    match suffix {
        "" => Ok(EvalResult::scalar(number)),
        "%" => Ok(EvalResult::new(
            number / 100.0,
            Unit::simple("%", BaseDimension::Custom("%".to_string())),
        )),
        unit_text => parse_unit(unit_text, scope.library())
            .map(|unit| EvalResult::new(number, unit))
            .map_err(|_| {
                invalid(format!(
                    "VALUE cannot read \"{}\" as a number: unknown unit \"{}\"",
                    text, unit_text
                ))
            }),
    }
}

/// Split `text` into the unsigned number it starts with and what follows.
///
/// The number is digits with an optional decimal part and an optional
/// exponent (`1.5e3`). Thousands separators are accepted only in proper
/// groups of three (`1,234,567.8`).
fn split_number(text: &str) -> Option<(f64, &str)> {
    let bytes = text.as_bytes();
    let digits_from = |mut at: usize| {
        while at < bytes.len() && bytes[at].is_ascii_digit() {
            at += 1;
        }
        at
    };

    let mut end = digits_from(0);
    let leading = end;
    let mut grouped = false;
    if (1..=3).contains(&leading) {
        while bytes.get(end) == Some(&b',') && digits_from(end + 1) == end + 4 {
            grouped = true;
            end += 4;
        }
    }
    // A comma left over next to the digits is a misplaced separator.
    if bytes.get(end) == Some(&b',') {
        return None;
    }
    let integer_end = end;
    let mut fraction_digits = 0;
    if bytes.get(end) == Some(&b'.') {
        let after = digits_from(end + 1);
        fraction_digits = after - end - 1;
        end = after;
    }
    if integer_end + fraction_digits == 0 {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let after = digits_from(exponent);
        if after > exponent {
            end = after;
        }
    }

    // Everything consumed is ASCII, so `end` is a character boundary.
    let literal = &text[..end];
    let number: f64 = if grouped {
        literal.replace(',', "").parse().ok()?
    } else {
        literal.parse().ok()?
    };
    number.is_finite().then_some((number, &text[end..]))
}

// ---------------------------------------------------------------------------
// TEXT
// ---------------------------------------------------------------------------

fn text(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let format = text_arg(scope, &args[1])?;
    if scope.is_blank(&args[0])? {
        return format_number(0.0, &format).map(EvalResult::text);
    }
    let value = scope.eval(&args[0])?;
    if let Some(b) = value.as_bool() {
        // Excel writes a logical value as TRUE or FALSE whatever the format.
        return Ok(EvalResult::text(boolean_text(b).to_string()));
    }
    match value.as_number() {
        // Excel returns text unchanged whatever the format.
        None => Ok(value),
        Some(number) if !number.is_finite() => Err(invalid(
            "TEXT requires a finite number to format".to_string(),
        )),
        Some(number) => format_number(number, &format).map(EvalResult::text),
    }
}

fn unsupported(format: &str, why: &str) -> EvalError {
    invalid(format!(
        "TEXT does not support the format \"{}\": {}",
        format, why
    ))
}

/// Format `value` with an Excel number format.
fn format_number(value: f64, format: &str) -> Result<String, EvalError> {
    if format.trim().eq_ignore_ascii_case("general") {
        return Ok(value.to_string());
    }
    let sections = split_sections(format).map_err(|why| unsupported(format, why))?;
    if sections.iter().any(|section| is_date_section(section)) {
        if sections.len() > 1 {
            return Err(unsupported(format, "date formats cannot have ';' sections"));
        }
        return format_date(value, &sections[0]).map_err(|why| unsupported(format, &why));
    }

    // One section: every value, with a minus sign for negatives.
    // Two: positives and zero; negatives. Three: positives; negatives; zero.
    let (section, show_minus) = match (sections.len(), value) {
        (1, v) => (&sections[0], v < 0.0),
        (3, 0.0) => (&sections[2], false),
        (2 | 3, v) if v < 0.0 => (&sections[1], false),
        (2 | 3, _) => (&sections[0], false),
        _ => {
            return Err(unsupported(
                format,
                "at most three ';' sections are supported",
            ))
        }
    };
    let body =
        format_numeric_section(value.abs(), section).map_err(|why| unsupported(format, why))?;
    Ok(if show_minus {
        format!("-{}", body)
    } else {
        body
    })
}

/// A format character, with whether it was quoted or escaped (and so stands
/// for itself).
type FormatChar = (char, bool);

/// Split a format on its unquoted `;` and mark quoted and escaped characters.
fn split_sections(format: &str) -> Result<Vec<Vec<FormatChar>>, &'static str> {
    let mut sections = vec![Vec::new()];
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        let section = sections.last_mut().ok_or("empty format")?;
        match c {
            '"' => loop {
                match chars.next() {
                    Some('"') => break,
                    Some(quoted) => section.push((quoted, true)),
                    None => return Err("a quoted literal is not closed"),
                }
            },
            '\\' => match chars.next() {
                Some(escaped) => section.push((escaped, true)),
                None => return Err("a backslash must be followed by a character"),
            },
            ';' => sections.push(Vec::new()),
            other => section.push((other, false)),
        }
    }
    Ok(sections)
}

fn is_date_section(section: &[FormatChar]) -> bool {
    section.iter().any(|&(c, literal)| {
        !literal && matches!(c.to_ascii_lowercase(), 'y' | 'm' | 'd' | 'h' | 's')
    })
}

// ----- number formats ------------------------------------------------------

/// One element of a numeric format section, in output order.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Literal(char),
    /// An integer digit placeholder; `true` for `0`, `false` for `#`.
    IntegerDigit(bool),
    Point,
    /// A decimal digit placeholder; `true` for `0`, `false` for `#`.
    DecimalDigit(bool),
    /// The exponent marker, with the letter typed and whether `+` is shown.
    Exponent(char, bool),
    /// An exponent digit placeholder; `true` for `0`, `false` for `#`.
    ExponentDigit(bool),
}

/// A parsed numeric format section.
struct NumericFormat {
    pieces: Vec<Piece>,
    /// Thousands separators between integer digits.
    grouping: bool,
    /// Power of ten the value is multiplied by before formatting (percent
    /// signs add 2, scaling commas subtract 3).
    shift: i32,
    scientific: bool,
}

fn parse_numeric_section(section: &[FormatChar]) -> Result<NumericFormat, &'static str> {
    #[derive(PartialEq)]
    enum Part {
        Integer,
        Decimal,
        Exponent,
    }

    // Where the digit placeholders of the mantissa are, to classify commas.
    let is_digit = |&(c, literal): &FormatChar| !literal && matches!(c, '0' | '#');
    let exponent_at = section
        .iter()
        .enumerate()
        .position(|(i, &(c, literal))| {
            !literal
                && matches!(c, 'E' | 'e')
                && matches!(section.get(i + 1), Some(&(sign, false)) if matches!(sign, '+' | '-'))
        })
        .unwrap_or(section.len());
    let mantissa = &section[..exponent_at];
    let first_digit = mantissa.iter().position(is_digit);
    let last_digit = mantissa.iter().rposition(is_digit);
    let point_at = mantissa
        .iter()
        .position(|&(c, literal)| !literal && c == '.');
    let last_integer_digit = mantissa[..point_at.unwrap_or(mantissa.len())]
        .iter()
        .rposition(is_digit);

    let mut format = NumericFormat {
        pieces: Vec::new(),
        grouping: false,
        shift: 0,
        scientific: false,
    };
    let mut part = Part::Integer;
    let mut index = 0;
    while index < section.len() {
        let (c, literal) = section[index];
        index += 1;
        if literal {
            format.pieces.push(Piece::Literal(c));
            continue;
        }
        match c {
            '0' | '#' => format.pieces.push(match part {
                Part::Integer => Piece::IntegerDigit(c == '0'),
                Part::Decimal => Piece::DecimalDigit(c == '0'),
                Part::Exponent => Piece::ExponentDigit(c == '0'),
            }),
            '.' => match part {
                Part::Integer => {
                    part = Part::Decimal;
                    format.pieces.push(Piece::Point);
                }
                _ => return Err("more than one decimal point"),
            },
            ',' => {
                let at = index - 1;
                let after_last_digit = last_digit.is_some_and(|last| {
                    at > last && section[last + 1..at].iter().all(|&(c, l)| !l && c == ',')
                });
                let between_integer_digits = matches!(
                    (first_digit, last_integer_digit),
                    (Some(first), Some(last)) if first < at && at < last
                );
                if part != Part::Exponent && after_last_digit {
                    format.shift -= 3;
                } else if between_integer_digits {
                    format.grouping = true;
                } else {
                    format.pieces.push(Piece::Literal(','));
                }
            }
            '%' => {
                format.shift += 2;
                format.pieces.push(Piece::Literal('%'));
            }
            'E' | 'e' if index - 1 == exponent_at && !format.scientific => {
                let plus = section[index].0 == '+';
                index += 1;
                format.scientific = true;
                part = Part::Exponent;
                format.pieces.push(Piece::Exponent(c, plus));
            }
            '?' => return Err("the ? placeholder and fractions are not supported"),
            '*' | '_' => return Err("fill and spacing codes (* and _) are not supported"),
            '@' => return Err("the @ text placeholder is not supported"),
            '[' | ']' => return Err("bracketed codes such as [Red] or [h] are not supported"),
            c if c.is_alphabetic() => {
                return Err("unknown letter code; put literal text in double quotes")
            }
            other => format.pieces.push(Piece::Literal(other)),
        }
    }

    if format.scientific {
        let has = |wanted: fn(&Piece) -> bool| format.pieces.iter().any(wanted);
        if !has(|p| matches!(p, Piece::ExponentDigit(_))) {
            return Err("the exponent needs digit placeholders, as in E+00");
        }
        if !has(|p| matches!(p, Piece::IntegerDigit(_) | Piece::DecimalDigit(_))) {
            return Err("scientific notation needs digit placeholders before E");
        }
    }
    Ok(format)
}

/// The decimal digits of a non-negative number.
///
/// The value is `0.d1 d2 d3 ... x 10^point`. Like Excel, only 15 significant
/// digits are kept, which is what makes `1.005` round to `1.01` at two
/// decimals although the nearest binary number is slightly below it.
#[derive(Debug, Clone)]
struct Decimal {
    digits: Vec<u8>,
    point: i32,
}

impl Decimal {
    fn new(value: f64) -> Self {
        if value == 0.0 || !value.is_finite() {
            return Self {
                digits: Vec::new(),
                point: 0,
            };
        }
        let formatted = format!("{:.14e}", value);
        let (mantissa, exponent) = formatted.split_once('e').unwrap_or((&formatted, "0"));
        let mut digits: Vec<u8> = mantissa
            .bytes()
            .filter(u8::is_ascii_digit)
            .map(|b| b - b'0')
            .collect();
        while digits.last() == Some(&0) {
            digits.pop();
        }
        Self {
            digits,
            point: exponent.parse::<i32>().unwrap_or(0) + 1,
        }
    }

    fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    /// Round half away from zero to `decimals` places and return the integer
    /// digits (empty for zero) and exactly `decimals` decimal digits.
    fn rounded(&self, decimals: usize) -> (Vec<u8>, Vec<u8>) {
        let mut digits = self.digits.clone();
        let mut point = self.point;
        let keep = i64::from(point) + decimals as i64;
        if keep < 0 {
            digits.clear();
        } else if (keep as usize) < digits.len() {
            let keep = keep as usize;
            let round_up = digits[keep] >= 5;
            digits.truncate(keep);
            if round_up {
                let mut at = keep;
                loop {
                    if at == 0 {
                        digits.insert(0, 1);
                        point += 1;
                        break;
                    }
                    at -= 1;
                    if digits[at] == 9 {
                        digits[at] = 0;
                    } else {
                        digits[at] += 1;
                        break;
                    }
                }
            }
        }

        let mut integer = Vec::new();
        let mut fraction = Vec::new();
        if point <= 0 {
            if !digits.is_empty() {
                fraction.resize(point.unsigned_abs() as usize, 0);
            }
            fraction.extend(&digits);
        } else {
            let point = point as usize;
            integer.extend(digits.iter().take(point));
            if !integer.is_empty() {
                integer.resize(point, 0);
            }
            fraction.extend(digits.iter().skip(point));
        }
        while integer.first() == Some(&0) {
            integer.remove(0);
        }
        fraction.resize(decimals, 0);
        (integer, fraction)
    }
}

/// Lay integer digits out over digit placeholders, right to left. Returns the
/// text each placeholder shows; digits beyond the placeholders go to the
/// first one. With no placeholder at all the digits are returned as overflow.
fn lay_out_integer(placeholders: &[bool], digits: &[u8], grouping: bool) -> Vec<String> {
    let digit_text = |from_right: usize, digit: u8| {
        let mut text = String::from(char::from(b'0' + digit));
        if grouping && from_right > 0 && from_right.is_multiple_of(3) {
            text.push(',');
        }
        text
    };
    let slots = placeholders.len().max(1);
    let mut shown = vec![String::new(); slots];
    for (slot, text) in shown.iter_mut().enumerate() {
        let from_right = slots - 1 - slot;
        // Digits that do not fit go in front of the first placeholder.
        if slot == 0 && digits.len() > slots {
            for (i, &digit) in digits[..digits.len() - slots].iter().enumerate() {
                text.push_str(&digit_text(digits.len() - 1 - i, digit));
            }
        }
        if from_right < digits.len() {
            text.push_str(&digit_text(
                from_right,
                digits[digits.len() - 1 - from_right],
            ));
        } else if placeholders.get(slot) == Some(&true) {
            text.push_str(&digit_text(from_right, 0));
        }
    }
    shown
}

fn format_numeric_section(magnitude: f64, section: &[FormatChar]) -> Result<String, &'static str> {
    let format = parse_numeric_section(section)?;
    let collect = |wanted: fn(&Piece) -> Option<bool>| -> Vec<bool> {
        format.pieces.iter().filter_map(wanted).collect()
    };
    let integer_slots = collect(|p| match p {
        Piece::IntegerDigit(zero) => Some(*zero),
        _ => None,
    });
    let decimal_slots = collect(|p| match p {
        Piece::DecimalDigit(zero) => Some(*zero),
        _ => None,
    });
    let exponent_slots = collect(|p| match p {
        Piece::ExponentDigit(zero) => Some(*zero),
        _ => None,
    });

    let mut decimal = Decimal::new(magnitude);
    decimal.point += format.shift;

    let decimals = decimal_slots.len();
    let (exponent, integer, fraction) = if format.scientific && !decimal.is_zero() {
        // The exponent is a multiple of the number of integer placeholders
        // ("##0.0E+0" is engineering notation); the mantissa keeps the rest.
        let step = integer_slots.len().max(1) as i32;
        let split = |decimal: &Decimal| {
            let leading = if integer_slots.is_empty() {
                decimal.point
            } else {
                decimal.point - 1
            };
            let exponent = leading.div_euclid(step) * step;
            let mantissa = Decimal {
                digits: decimal.digits.clone(),
                point: decimal.point - exponent,
            };
            let (integer, fraction) = mantissa.rounded(decimals);
            (exponent, integer, fraction)
        };
        let (exponent, integer, fraction) = split(&decimal);
        if integer.len() > integer_slots.len() {
            // Rounding carried into a new digit (9.99 -> 10.0): the value
            // is now exactly a power of ten.
            split(&Decimal {
                digits: vec![1],
                point: exponent + integer.len() as i32,
            })
        } else {
            (exponent, integer, fraction)
        }
    } else {
        let (integer, fraction) = decimal.rounded(decimals);
        (0, integer, fraction)
    };

    let has_digits =
        !(integer_slots.is_empty() && decimal_slots.is_empty() && exponent_slots.is_empty());
    let integer_text = lay_out_integer(&integer_slots, &integer, format.grouping);
    let exponent_digits: Vec<u8> = exponent
        .unsigned_abs()
        .to_string()
        .bytes()
        .map(|b| b - b'0')
        .collect();
    let exponent_text = lay_out_integer(&exponent_slots, &exponent_digits, false);

    // Trailing `#` decimal placeholders show nothing for trailing zeros.
    let decimals_shown = (0..decimal_slots.len())
        .rev()
        .find(|&i| decimal_slots[i] || fraction[i] != 0)
        .map_or(0, |i| i + 1);

    let mut output = String::new();
    let (mut integer_seen, mut decimal_seen, mut exponent_seen) = (0, 0, 0);
    // Integer digits with no placeholder to sit in ("12.5" under ".00") go
    // in front of the decimal point or the first decimal placeholder.
    let mut overflow = (has_digits && integer_slots.is_empty())
        .then(|| integer_text.concat())
        .filter(|text| !text.is_empty());
    for piece in &format.pieces {
        if matches!(
            piece,
            Piece::Point | Piece::DecimalDigit(_) | Piece::Exponent(..)
        ) {
            if let Some(text) = overflow.take() {
                output.push_str(&text);
            }
        }
        match piece {
            Piece::Literal(c) => output.push(*c),
            Piece::IntegerDigit(_) => {
                output.push_str(&integer_text[integer_seen]);
                integer_seen += 1;
            }
            Piece::Point => output.push('.'),
            Piece::DecimalDigit(_) => {
                if decimal_seen < decimals_shown {
                    output.push(char::from(b'0' + fraction[decimal_seen]));
                }
                decimal_seen += 1;
            }
            Piece::Exponent(letter, plus) => {
                output.push(*letter);
                if exponent < 0 {
                    output.push('-');
                } else if *plus {
                    output.push('+');
                }
            }
            Piece::ExponentDigit(_) => {
                output.push_str(&exponent_text[exponent_seen]);
                exponent_seen += 1;
            }
        }
    }
    if let Some(text) = overflow {
        output.push_str(&text);
    }
    Ok(output)
}

// ----- date formats --------------------------------------------------------

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// Last serial day Excel can show: 9999-12-31.
const MAX_SERIAL_DAY: i64 = 2_958_465;

/// One element of a date format.
#[derive(Debug, Clone, PartialEq)]
enum DatePiece {
    Literal(char),
    /// A run of one code letter (lower-cased) and its length.
    Code(char, usize),
    /// `AM/PM` (true) or `A/P` (false), with whether it was typed in lower case.
    Meridiem(bool, bool),
}

fn parse_date_section(section: &[FormatChar]) -> Result<Vec<DatePiece>, String> {
    let unquoted_starts_with = |from: usize, word: &str| {
        word.chars().enumerate().all(|(offset, expected)| {
            matches!(section.get(from + offset), Some(&(c, false)) if c.eq_ignore_ascii_case(&expected))
        })
    };

    let mut pieces = Vec::new();
    let mut index = 0;
    while index < section.len() {
        let (c, literal) = section[index];
        if literal {
            pieces.push(DatePiece::Literal(c));
            index += 1;
            continue;
        }
        if unquoted_starts_with(index, "am/pm") {
            pieces.push(DatePiece::Meridiem(true, c.is_lowercase()));
            index += 5;
            continue;
        }
        if unquoted_starts_with(index, "a/p") {
            pieces.push(DatePiece::Meridiem(false, c.is_lowercase()));
            index += 3;
            continue;
        }
        let lower = c.to_ascii_lowercase();
        match lower {
            'y' | 'm' | 'd' | 'h' | 's' => {
                let run = section[index..]
                    .iter()
                    .take_while(|&&(next, quoted)| !quoted && next.to_ascii_lowercase() == lower)
                    .count();
                pieces.push(DatePiece::Code(lower, run));
                index += run;
            }
            '0' | '#' => {
                return Err(
                    "digit placeholders cannot be mixed with date codes (fractional seconds are not supported)"
                        .to_string(),
                )
            }
            '[' | ']' => return Err("elapsed-time codes such as [h] are not supported".to_string()),
            other if other.is_alphabetic() => {
                return Err(format!(
                    "unknown date code \"{}\"; put literal text in double quotes",
                    c
                ))
            }
            _ => {
                pieces.push(DatePiece::Literal(c));
                index += 1;
            }
        }
    }
    Ok(pieces)
}

use super::datetime::serial_to_ymd;

fn format_date(serial: f64, section: &[FormatChar]) -> Result<String, String> {
    let pieces = parse_date_section(section)?;
    let out_of_range = || {
        format!(
            "{} is not a date serial number (0 to {})",
            serial, MAX_SERIAL_DAY
        )
    };
    if !(0.0..(MAX_SERIAL_DAY + 1) as f64).contains(&serial) {
        return Err(out_of_range());
    }
    // Round to the nearest second, as Excel does when it shows a time.
    let total_seconds = (serial * 86_400.0).round() as i64;
    let day = total_seconds.div_euclid(86_400);
    let seconds_of_day = total_seconds.rem_euclid(86_400);
    let (year, month, day_of_month) = serial_to_ymd(day).ok_or_else(out_of_range)?;
    // Excel's weekday is plain arithmetic on the serial: day 1 is a Sunday.
    let weekday = WEEKDAYS[((day + 6) % 7) as usize];
    let month_name = MONTHS[(month as usize).saturating_sub(1).min(11)];
    let (hour, minute, second) = (
        seconds_of_day / 3600,
        seconds_of_day / 60 % 60,
        seconds_of_day % 60,
    );
    let twelve_hour = pieces
        .iter()
        .any(|piece| matches!(piece, DatePiece::Meridiem(..)));

    // `m` and `mm` are minutes right after an hour code or right before a
    // seconds code; otherwise they are the month.
    let codes: Vec<(usize, char)> = pieces
        .iter()
        .enumerate()
        .filter_map(|(i, piece)| match piece {
            DatePiece::Code(letter, _) => Some((i, *letter)),
            _ => None,
        })
        .collect();
    let is_minutes = |piece_index: usize| {
        let Some(at) = codes.iter().position(|&(i, _)| i == piece_index) else {
            return false;
        };
        let previous = at.checked_sub(1).map(|i| codes[i].1);
        let next = codes.get(at + 1).map(|&(_, letter)| letter);
        previous == Some('h') || next == Some('s')
    };

    let mut output = String::new();
    for (index, piece) in pieces.iter().enumerate() {
        match *piece {
            DatePiece::Literal(c) => output.push(c),
            DatePiece::Meridiem(full, lower) => {
                let label = match (full, hour < 12) {
                    (true, true) => "AM",
                    (true, false) => "PM",
                    (false, true) => "A",
                    (false, false) => "P",
                };
                if lower {
                    output.push_str(&label.to_lowercase());
                } else {
                    output.push_str(label);
                }
            }
            DatePiece::Code('y', run) => {
                if run <= 2 {
                    output.push_str(&format!("{:02}", year % 100));
                } else {
                    output.push_str(&format!("{:04}", year));
                }
            }
            DatePiece::Code('m', run) if run <= 2 && is_minutes(index) => {
                output.push_str(&padded(minute, run));
            }
            DatePiece::Code('m', run) => match run {
                1 | 2 => output.push_str(&padded(i64::from(month), run)),
                3 => output.push_str(&month_name[..3]),
                4 => output.push_str(month_name),
                5 => output.push_str(&month_name[..1]),
                _ => return Err("month codes are m, mm, mmm, mmmm or mmmmm".to_string()),
            },
            DatePiece::Code('d', run) => match run {
                1 | 2 => output.push_str(&padded(i64::from(day_of_month), run)),
                3 => output.push_str(&weekday[..3]),
                _ => output.push_str(weekday),
            },
            DatePiece::Code('h', run) if run <= 2 => {
                let shown = match (twelve_hour, hour % 12) {
                    (false, _) => hour,
                    (true, 0) => 12,
                    (true, other) => other,
                };
                output.push_str(&padded(shown, run));
            }
            DatePiece::Code('s', run) if run <= 2 => output.push_str(&padded(second, run)),
            DatePiece::Code(letter, run) => {
                return Err(format!(
                    "\"{}\" is not a date or time code",
                    letter.to_string().repeat(run)
                ))
            }
        }
    }
    Ok(output)
}

/// A number padded with zeros to `width` digits.
fn padded(number: i64, width: usize) -> String {
    format!("{:0width$}", number, width = width)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digits(value: f64, decimals: usize) -> (String, String) {
        let to_text = |digits: Vec<u8>| digits.iter().map(|d| char::from(b'0' + d)).collect();
        let (integer, fraction) = Decimal::new(value).rounded(decimals);
        (to_text(integer), to_text(fraction))
    }

    #[test]
    fn decimal_rounds_half_away_from_zero_on_fifteen_digits() {
        assert_eq!(digits(2.5, 0), ("3".into(), "".into()));
        assert_eq!(digits(1.005, 2), ("1".into(), "01".into()));
        assert_eq!(digits(0.045, 2), ("".into(), "05".into()));
        assert_eq!(digits(999.995, 2), ("1000".into(), "00".into()));
        assert_eq!(digits(0.0004, 2), ("".into(), "00".into()));
        assert_eq!(digits(0.5, 0), ("1".into(), "".into()));
        assert_eq!(digits(0.05, 0), ("".into(), "".into()));
        assert_eq!(
            digits(1.0e20, 1),
            ("1".to_string() + &"0".repeat(20), "0".into())
        );
        assert_eq!(digits(0.0, 2), ("".into(), "00".into()));
    }

    #[test]
    fn wildcard_runs_match_at_the_earliest_position() {
        let chars = |text: &str| text.chars().collect::<Vec<_>>();
        let matches = |pattern: &str, text: &str| {
            pattern_matches_at(&wildcard_pattern(pattern), &chars(text))
        };
        assert!(matches("a*b*c", "aXbXbXc"));
        assert!(matches("a*", "a"));
        assert!(matches("", "anything"));
        assert!(matches("?b", "ab"));
        assert!(!matches("?b", "b"));
        assert!(!matches("a*c", "ab"));
        assert!(matches("~*", "*x"));
        assert!(!matches("~*", "x"));
    }

    #[test]
    fn split_number_accepts_only_proper_thousands_groups() {
        assert_eq!(split_number("1,234.5 m"), Some((1234.5, " m")));
        assert_eq!(split_number("1,234,567"), Some((1_234_567.0, "")));
        assert_eq!(split_number("1,23"), None);
        assert_eq!(split_number("1234,567"), None);
        assert_eq!(split_number(".5"), Some((0.5, "")));
        assert_eq!(split_number("5."), Some((5.0, "")));
        assert_eq!(split_number("."), None);
        assert_eq!(split_number("1e3"), Some((1000.0, "")));
        assert_eq!(split_number("5EUR"), Some((5.0, "EUR")));
        assert_eq!(split_number("m"), None);
    }

    #[test]
    fn serial_days_follow_the_1900_date_system() {
        assert_eq!(serial_to_ymd(1), Some((1900, 1, 1)));
        assert_eq!(serial_to_ymd(59), Some((1900, 2, 28)));
        assert_eq!(serial_to_ymd(60), Some((1900, 2, 29)));
        assert_eq!(serial_to_ymd(61), Some((1900, 3, 1)));
        assert_eq!(serial_to_ymd(45_292), Some((2024, 1, 1)));
        assert_eq!(serial_to_ymd(MAX_SERIAL_DAY), Some((9999, 12, 31)));
        assert_eq!(serial_to_ymd(MAX_SERIAL_DAY + 1), None);
    }
}
