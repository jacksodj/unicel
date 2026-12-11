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
formats/  json.rs (.usheet), excel.rs (export)  ── read and write the core model
```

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
| `units::algebra` | Pure unit algebra: multiply, divide, cancel across scales, raise to a power, compound conversion. |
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

## Known gaps

Tracked in `docs/DECISIONS.md` under "Open questions": the command layer
still holds display-conversion and input-parsing rules that belong in `core`.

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
