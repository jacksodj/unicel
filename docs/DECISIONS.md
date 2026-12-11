# Decision log

Decisions made while working on Unicel without the owner in the loop, for
review afterwards. Each entry says what was decided, why, and how to reverse
it. Newest entries go at the bottom of their section. Entries marked
**Open** need an owner decision.

## Engine architecture

### D1. Addition and subtraction take the left operand's unit

**Decided.** `1 m + 50 cm` is `1.5 m`; `1 min - 15 s` is `0.75 min`.

There were two evaluators with different rules. The standalone `Evaluator`
(used only by tests) converted both operands to the finer unit (`150 cm`).
The sheet evaluator the app runs converted the right operand to the left's
unit. The design spec says "Result takes first operand's unit", and the Excel
export assumes the same. The unified evaluator follows the spec and the
shipped behaviour.

*Changed tests:* `test_add_compatible_units`, `test_minute_minus_seconds`.
*To reverse:* change `Arithmetic::additive` in `core/formula/arithmetic.rs`
to pick `UnitLibrary::get_finer_unit` and restore the two tests.

### D2. One evaluator, parameterised by a context

**Decided.** `SheetEvaluator` (private to `sheet.rs`) is gone. `Evaluator`
takes an `EvalContext`; `Sheet` supplies one. The standalone evaluator
therefore gained every function and the comparison operators it used to
reject.

*To reverse:* not recommended; the duplicate was the source of D1.

### D3. Functions live in a registry and describe themselves

**Decided.** Each function is a body plus a `FunctionSpec` (name, aliases,
arity, category, signature, summary, unit rule, Excel export mode). The
registry checks argument counts centrally, so the wording of "wrong number of
arguments" errors changed to one format:
`POWER requires exactly 2 arguments: POWER(base, exponent) (got 1)`.

### D4. `CEIL` is an alias of `CEILING`, with optional significance

**Decided.** In a sheet, `CEILING` accepted one argument only; the standalone
evaluator accepted `CEILING(value, significance)`. Both names now accept one
or two arguments everywhere.

### D5. Ranges are rectangles

**Decided.** `SUM(A1:B10)` works. It used to fail with "Only single-column
ranges supported in MLP". `Sheet::get_range` follows the same rule.

### D6. A range depends on every cell inside it

**Decided (bug fix).** The dependency graph recorded only the two corner
cells of a range, so editing `A2` did not recalculate `=SUM(A1:A3)`. It now
records every cell in the rectangle. Cost: one graph edge per cell in the
range. Whole-column references are not in the grammar, so ranges stay small.

### D7. Text passed to a numeric function is an error, not a panic

**Decided (bug fix).** `=ABS("x")` and similar used to panic through
`EvalResult::numeric_value`. Engine code now uses `require_number`, which
returns `InvalidOperation`. `numeric_value` remains for callers that have
already checked the value is a number.

### D8. Unit compatibility compares normalised dimensions

**Decided (bug fix).** `Unit::is_compatible` compared the dimension lists as
written, so `m*s` and `s*m` were "incompatible". It now compares exponent
maps (`Dimension::exponents`).

### D9. Addition falls back to compound conversion

**Decided.** `Arithmetic::align` tries the simple conversion table and then
part-by-part compound conversion, so `$/quarter + $/year` adds instead of
failing. `CONVERT` already did this.

### D10. Clippy is clean across all targets

**Decided.** Fixed the lints that kept `ci.yml` red on `main` (examples,
tests and library), with no behaviour change.

### D11. `src-tauri/gen/schemas/linux-schema.json` is committed

**Decided.** The macOS and desktop schemas were already tracked; a Linux
build generates this one. Tracking it keeps Linux working trees clean.
*To reverse:* `git rm --cached` it and add it to `.gitignore`.

## Formula language

### D12. Operators follow Excel's precedence

**Decided.** The grammar gained comparison (`= <> < <= > >=`), concatenation
(`&`), power (`^`) and postfix percent (`50%`), with Excel's precedence:
comparison, then `&`, then `+ -`, then `* /`, then `^`, then unary minus.
As in Excel, `^` is left-associative (`2^3^2` is 64) and unary minus binds
tighter than `^` (`-2^2` is 4).

### D13. `5m^2` is five square metres

**Decided.** An integer exponent directly after a unit belongs to the unit,
so `5m^2` is the literal `5 m^2`, not `(5 m)^2 = 25 m^2`. Write `(5m)^2` to
square the quantity. This matches how a typed cell value `5 m^2` reads.

### D14. Unit literals stop before a reference or a call

**Decided (bug fix).** `=100m/A1` used to fail to parse because the unit
swallowed `/A`. A unit term joined by `/` or `*` must not be followed by a
digit or `(`, so `100m/A1` is a division and `2m*SUM(A1:A2)` a product.

### D15. Booleans are the numbers 1 and 0

**Decided for now.** `TRUE`, `FALSE` and comparisons evaluate to
dimensionless 1 or 0, as the existing `GT`/`AND`/`IF` functions already did.
A cell holding `=A1>B1` shows `1`, where Excel shows `TRUE`. A separate
boolean value type would touch the file format and the frontend; see O3.

### D16. Printed formulas parse back to the same tree

**Decided (bug fix).** Inserting or deleting rows and columns rewrites
formulas by printing the AST. The printer emitted `==`, `!=` and infix
`AND`/`OR`, none of which the grammar accepts. It now prints `=`, `<>` and
the `AND(...)`, `OR(...)`, `NOT(...)` functions, and escapes quotes in
strings. A round-trip test covers it.

### D17. The Excel baseline is 150 functions

**Decided.** `core/formula/functions/baseline.rs` lists the Excel functions
treated as core: math and trigonometry, aggregates and conditional
aggregates, descriptive statistics, logical, information, text, lookup,
time-value-of-money, and date/time. `docs/FUNCTIONS.md` is generated from the
registry and shows progress against it. Left out on purpose: dynamic-array
functions (`FILTER`, `SORT`, `UNIQUE`), database functions, engineering and
cube functions, and anything that needs cross-sheet references.

### D18. Dates are Excel serial day numbers

**Decided for now.** Date functions take and return serial day numbers
(1900 date system), as Excel does internally. There is no date value type or
date display format yet, so `=TODAY()` shows a number unless wrapped in
`TEXT(..., "yyyy-mm-dd")`. Durations that date functions return (`DAYS`,
`DATEDIF`) carry time units. See O4.

## Unit rules

### D19. Incompatible units fail soft (owner correction)

**Decided by the owner.** I had left the engine returning an
`IncompatibleUnits` error for `5m + 10s` and logged it as an open question.
The user guide and the design spec are explicit: Unicel shows a warning,
still performs the operation, and the result is dimensionless. The engine now
does that:

- `+` and `-` on incompatible units (including a unit and a plain number)
  calculate on the raw numbers, return a dimensionless result and a warning.
- Aggregates that need a common unit (`SUM`, `AVERAGE`, `MIN`, `MAX`,
  `MEDIAN`, `STDEV`, `VAR` and the new ones built on `align_all`) follow the
  same rule over a mixed set.
- The warning is attached to the formula's final result even when the
  mismatch is nested (`=(5m + 10s) * 2`), stored on the cell, and cleared
  when the inputs are fixed.

*Judgement calls inside this, for review:* (a) comparisons across dimensions
(`5m > 10s`) and conversions (`CONVERT`, a `CEILING` significance in another
dimension) are still errors, since there is no raw-number answer that means
anything; (b) a warning is not inherited by other cells that reference the
warned cell, which see an ordinary dimensionless number.

*Changed test:* `test_add_incompatible_units`. *New:*
`tests/incompatible_units.rs`.

## Open questions

### O1. Incompatible additions: error or soft warning?

**Resolved by the owner: soft warning.** See D19.

### O2. Command layer holds domain rules

**Open (planned).** `commands/workbook.rs` contains display conversion, unit
parsing and cell-input parsing that duplicate or belong in `core`. Planned as
its own change so the engine refactor stays reviewable.

### O3. A boolean value type

**Open.** See D15. Adding `Boolean` to `CellValue`/`EvalValue` would let
cells show `TRUE`/`FALSE` and make `ISLOGICAL` meaningful. It changes the
`.usheet` schema and the frontend cell type.

### O4. A date value type

**Open.** See D18. Options: a `date` unit with special arithmetic
(`date - date = days`), or a number format on the cell as in Excel.
