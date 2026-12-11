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

## Open questions

### O1. Incompatible additions: error or soft warning?

**Open.** The design spec and `AGENTS.md` say `5m + 10s` should still
calculate, mark the cell with a warning and give a dimensionless result. The
code returns an error (`IncompatibleUnits`) and existing tests assert that.
`EvalResult.warning` and `Cell.warning` exist but nothing sets them from
arithmetic. Left as is until the owner chooses.

### O2. Command layer holds domain rules

**Open (planned).** `commands/workbook.rs` contains display conversion, unit
parsing and cell-input parsing that duplicate or belong in `core`. Planned as
its own change so the engine refactor stays reviewable.
