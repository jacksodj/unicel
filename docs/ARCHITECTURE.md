# Architecture

How the Rust engine is put together, what each module owns, and the contracts
between them. Read this before changing the calculation engine. The design
spec in `requirements/` says what the product should do; this file says how
the code is arranged to do it.

## Layers

```
frontend (React)  ──Tauri commands──▶  commands/      thin adapters, no domain rules
                                        │
MCP server        ──tool calls──────▶  mcp/           thin adapters, no domain rules
                                        │
                                        ▼
                                       core/          the engine (no I/O, no Tauri)
                                        ▲
formats/  json.rs (.usheet), excel/ (export)   ── read and write the core model
```

The Tauri command wrappers and app start-up are in `app_builder.rs`, which
the desktop binary (`main.rs`) and the iOS entry point (`lib.rs`) share;
`ios_support.rs` holds the iOS file handling (importing shared workbooks
into the app's folder, seeding the examples) and is a no-op elsewhere.

Dependencies point inward: `commands`, `mcp` and `formats` depend on `core`;
`core` depends on none of them. Inside `core`, dependencies run one way:

```
workbook ─▶ table ─▶ formula ─▶ units
                └──▶ cell ────▶ units
address  (used by table, formula and formats)
```

`formula` does not depend on `table`. It sees cells only through the
`EvalContext` trait, which `table::Sheet` implements.

## Modules in `src-tauri/src/core`

| Module | Owns |
| --- | --- |
| `address` | `CellAddr`, `CellRange`, column letter ↔ number conversion. The only place that parses A1 addresses. |
| `units` | `Unit`, `Dimension`, `UnitLibrary` (units and conversion factors). `units::parser` is the one unit parser: `parse_unit` (strict, for formulas and MCP), `parse_unit_lenient` (cell input; unknown symbols become custom units), `UnitTerms` (the shared tokenizer), `symbol_dimension`. |
| `units::algebra` | Pure unit algebra: multiply, divide, cancel across scales, raise to a power. |
| `units::convert` | `Converter`: the one place a value is converted between units (simple, compound, temperature, currency with an explicit `RateSource`). Every other layer calls it. |
| `cell` | `Cell` and `CellValue`: a value, its storage unit, optional display unit, formula text and warning. |
| `formula::ast`, `formula::parser` | Formula text → `Expr` tree (pest grammar in `formula.pest`). |
| `formula::value` | `EvalResult` (`value`, `unit`, `warning`) and `EvalError`. |
| `formula::context` | `EvalContext`: where cell and name values come from. `NoContext` for bare formulas. |
| `formula::arithmetic` | `Arithmetic`: the one implementation of unit-aware `+ - * /`, negation and comparison. |
| `formula::functions` | `FormulaFunction`, `FunctionSpec`, `FunctionRegistry`, `CallScope`, and one file per function category. |
| `formula::evaluator` | `Evaluator`: walks an `Expr` using a context, the arithmetic and a registry. |
| `formula::rewrite` | Rewrites references in an `Expr` when rows or columns are inserted or deleted. |
| `table::dependency` | `DependencyGraph`: which cells a formula reads, cycle detection, recalculation order. |
| `table::sheet` | `Sheet`: cell storage, dependency maintenance, recalculation, row/column structure edits. |
| `workbook` | `Workbook`: sheets, named ranges, settings. |
| `settings` | `UnitPreferences`: preferred units per dimension, rate period, currency. |
| `conversion` | Display conversion: `display_unit`, `convert_value`, `display_value` (stored value → shown value and unit, storage untouched), `format_unit`. |
| `cell_input` | Parsing what the user typed: `parse_cell_input` (inline `label:` definitions), `parse_cell_entry` (empty, formula, number with unit, percentage, currency amount, or text). |

## Contracts

These are the interfaces other code is allowed to rely on. Each trait's
documentation states its contract in full; the summary is here.

### `EvalContext` (`formula/context.rs`)

The evaluator's only view of the world outside a formula.

- `cell(addr) -> CellContent` returns the stored content of one cell:
  `Missing`, `Empty`, `Number(value, unit)`, `Text` or `Error`.
- `named(name) -> EvalResult` returns a named value or `NamedRefNotFound`.
- `range(range)` returns every cell of a rectangle in row-major order. The
  default calls `cell` per address.
- `sheet_cell(sheet, addr)` and `sheet_range(sheet, range)` read another
  sheet by name (matched ignoring case) with the same rules; a sheet that
  does not exist is `#REF!`. The defaults know no other sheet. The
  workbook's context implements them, and keeps one dependency graph over
  every sheet (nodes are sheet + cell) for calculation order and cycles.
- Pure for the length of one evaluation. It never recalculates; the caller
  evaluates cells in dependency order.

Implementations: `SheetContext` (private to `table::sheet`), `NoContext`, and
map-backed contexts in tests.

### `FormulaFunction` and `FunctionSpec` (`formula/functions/mod.rs`)

- A function receives unevaluated arguments and a `CallScope`. It may evaluate
  lazily (`IF`) or inspect an argument's shape (`CONVERT`'s unit literal).
- The registry checks the argument count against `spec.arity` before the call.
- A function never panics; bad input is an `Err(EvalError)`.
- The result unit follows the rule written in `spec.units`.
- `spec.excel` says how the Excel exporter writes a call (`Native`,
  `Renamed`, `Operator`, `Custom`, `ValueOnly`).

`FunctionRegistry::standard()` holds the built-ins. A registry can be cloned
and extended, then handed to `Evaluator::with_functions`.

### `Arithmetic` (`formula/arithmetic.rs`)

- Add and subtract need operands of one dimension; the result takes the left
  operand's unit. `+` with a text operand concatenates.
- Multiply and divide combine units and cancel matching ones, converting
  across scales. A percentage is a pure multiplier.
- Comparison needs one dimension and compares in the left operand's unit;
  text compares with text, ignoring case.
- `align` and `align_all` express values in a target unit; aggregates use
  them, so "convert everything to the first value's unit" exists once.

### `Dimension::exponents` (`units/mod.rs`)

The normal form of a dimension: a map from base dimension to net exponent.
`Unit::is_compatible` compares these maps, so `m*s` and `s*m` are the same
dimension. Tests and the dimensional checks use it as the reference model.

## How to add a formula function

1. Pick the file for its category under `core/formula/functions/` (or add one
   and call its `register` from `FunctionRegistry::standard`).
2. Write the body as `fn(&CallScope, &[Expr]) -> Result<EvalResult, EvalError>`.
   Use `scope.number`, `scope.numbers`, `scope.values` and
   `scope.arithmetic()` rather than re-implementing conversion.
3. Register it with a complete `FunctionSpec`, including the unit rule and
   the Excel export mode.
4. Add tests: a unit test beside the code or a file under `src-tauri/tests/`.
5. Extend `formula.pest` only if the function needs new syntax.

The evaluator and the sheet do not change.

## Excel export

`formats/excel/` turns a workbook into an `.xlsx` that recalculates to
Unicel's numbers. It is three steps with one job each:

| File | Role |
| --- | --- |
| `translate.rs` | Formula tree to Excel formula text. Pure. Units come from the engine: each sub-expression is evaluated to learn its unit, and a conversion factor is emitted wherever `Arithmetic` would convert. Functions are written according to `FunctionSpec.excel`. The answer is a formula or "value only" with a reason. |
| `plan.rs` | `plan_export(&Workbook) -> ExportPlan`: every cell's position, value, unit and (optional) Excel formula, plus conversion factors and names. Pure, and public so tests can inspect it. |
| `plain.rs` | Evaluates an Excel formula over the plan the way Excel sees it: plain numbers, no units. |
| `conversions.rs` | The named factors on the Conversions sheet. |
| `limits.rs` | What Excel accepts: argument counts per function and formula size limits. A formula outside them is exported as its value. |
| `writer.rs` | `ExportPlan` to `.xlsx`. The only part that touches the file. |

**Fidelity invariant.** Every formula cell is exported either as a value
with a stated reason, or as an Excel formula that, evaluated over plain
numbers, equals Unicel's value. The planner checks each formula it is about
to write and demotes any that disagree, so a translator defect cannot ship
a wrong formula. Formulas that call a volatile function (`NOW`, `RAND`)
are written without the check, since there is no fixed value to compare.

Tests: `tests/excel_fidelity.rs` asserts the invariant for hand-built
workbooks, the example workbooks and every registered function, and that
the important cases really are formulas. `tests/excel_libreoffice.rs`
exports, lets LibreOffice recalculate with cached results off, and compares
every formula cell; it skips with a notice where `soffice` is not installed.
`cargo run --example excel_check -- <dir>` writes the same workbooks with
an `Excel Check` sheet that reports, in whatever application opens them,
how many formulas differ from Unicel's values (D52): the way to verify in
Excel itself.
`tests/excel_gnumeric.rs` does the same with Gnumeric (`ssconvert`), an
unrelated implementation, with its five known departures from Excel named
and counted (D44, D53).

**Portability.** Where spreadsheet applications disagree (`XLOOKUP`
support, two-digit years, dates before March 1900, tied modes, fractional
`TIME` arguments) the translator writes a form all of them compute the
same way, or the value. See D39 in `docs/DECISIONS.md`.

## Known gaps

Tracked in `docs/DECISIONS.md` under "Open questions".

## Incompatible units fail soft

Adding, subtracting or aggregating values whose units cannot be reconciled
(`5m + 10s`, `SUM` over metres and seconds, `5m + 3`) is not an error. The
operation runs on the raw numbers, the result is dimensionless, and a warning
is raised. `Arithmetic` records the warning in a sink owned by the
`Evaluator`; the outermost `eval` attaches everything collected to
`EvalResult.warning`, and `Sheet::recalculate` stores it on the cell
(`Cell::warning`), which the grid shows as the warning marker and tooltip.
Comparisons and explicit conversions between different dimensions remain
errors, because they have no number to fall back on.
