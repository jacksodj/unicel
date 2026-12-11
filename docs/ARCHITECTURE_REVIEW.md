# Architecture review

A review of the whole codebase against SOLID design principles and
interface contracts, with what was changed as a result and what is left.
`docs/ARCHITECTURE.md` describes the design as it now stands;
`docs/DECISIONS.md` records each decision and how to reverse it.

## Summary

| Area | State before | State now |
| --- | --- | --- |
| Formula engine | Two evaluators with different rules; a 4,471-line `sheet.rs` holding parsing glue, a private evaluator, unit algebra and the dependency graph | One `Evaluator` behind an `EvalContext`; `sheet.rs` is about 800 lines; unit algebra, addresses and the dependency graph are modules of their own |
| Functions | 29, in two `match` statements | 158 in a registry; each declares its arity, unit rule and Excel export mode |
| Unit rules | Stated in several places, sometimes differently | Stated once, in `Arithmetic`; incompatible units fail soft with a warning, as the user guide says |
| Unit parsing | Three parsers (formulas, typed cells, file loading) that disagreed | One parser with a strict and a lenient mode |
| Command layer | 1,680 lines including unit parsing and conversion maths | 951 lines of orchestration; the rules are in `core` |
| Excel export | One 1,835-line file rewriting formula text with string matching | `translate` / `plan` / `write`, with an invariant checked for every formula |
| Tests | Example-based only | 807 tests, including five property-based suites and LibreOffice recalculation of the export |
| CI | Red on `main` (lint) | Green on Linux, macOS and Windows |

## Findings and what was done, by principle

### Single responsibility

- **`sheet.rs` did five jobs** (storage, evaluation, unit algebra,
  dependency tracking, structural edits). *Done:* evaluation moved to the
  shared `Evaluator`; unit algebra to `units::algebra`; the graph to
  `table::dependency`; address arithmetic to `core::address`; formula
  rewriting to `formula::rewrite`.
- **The command layer held domain rules** (a second unit parser, cell-input
  parsing, display conversion). *Done:* `core::units::parser`,
  `core::cell_input`, `core::conversion`.
- **The Excel exporter mixed translation, planning and file writing.**
  *Done:* three modules; only `writer.rs` touches the file.
- **Whole-sheet recalculation was copied into two commands.** *Done:*
  `Workbook::recalculate_active_sheet`.

### Open/closed

- **Adding a function meant editing the evaluator.** *Done:* a function is
  one registration in `functions/<category>.rs`. The evaluator, the sheet,
  the catalogue (`docs/FUNCTIONS.md`), the property test that calls every
  function and the export all pick it up from the registry.
- **The exporter listed function names.** *Done:* it reads each function's
  `ExcelExport` mode; only the handful of `Custom` rewrites name a function.

### Liskov substitution and interface contracts

- **Two evaluators behaved differently for the same formula** (`1 m + 50 cm`
  was `150 cm` in one and `1.5 m` in the other). *Done:* one evaluator; any
  `EvalContext` can stand in for a sheet, and `tests/engine_contracts.rs`
  exercises that with a map-backed context.
- **Contracts were implicit.** *Done:* `EvalContext`, `FormulaFunction`,
  `FunctionSpec`, `Arithmetic` and `Dimension::exponents` document what an
  implementer must guarantee (`docs/ARCHITECTURE.md`, "Contracts"), and the
  property suites check those guarantees: a function never panics and
  always rejects a wrong argument count; printed formulas parse back to the
  same tree; incremental recalculation equals a full rebuild.

### Interface segregation

- **Function bodies had the whole evaluator in reach.** *Done:* they receive
  a `CallScope`, which offers evaluation of an argument, typed argument
  readers, range access and `Arithmetic`, and nothing else.

### Dependency inversion

- **The evaluator depended on `Sheet`.** *Done:* it depends on the
  `EvalContext` trait; `Sheet` supplies an implementation. The export's
  plain-number check and the tests supply others.
- **Unit conversion was reached through concrete helpers scattered across
  layers.** *Done:* everything goes through `Arithmetic` (bound to a
  `UnitLibrary`) or `core::conversion`.

### Correctness defects found along the way

The review and the checks it added found defects that predate this work.
All are fixed and covered by tests; `docs/DECISIONS.md` has the detail.

- Editing a cell inside a range did not recalculate formulas over that
  range (only the range's corner cells were tracked).
- Deleting a row or column could lose data; inserting one blanked the
  value of every formula cell.
- A formula rejected as circular left the cell disconnected from its real
  inputs.
- `(5 ft)^2` gave `25 m^2`; `1 km / 300 m` did not cancel; the conversion
  table gave different answers by different paths.
- Text passed to a numeric function could panic the engine.
- The Excel export wrote formulas Excel could not read (`5m`, `GT(...)`),
  dropped brackets (`10-(2+3)` became `10-2+3`) and omitted conversion
  factors when adding different scales.

## What remains

Open items are listed with their reasons under "Open questions" in
`docs/DECISIONS.md` (O3, O4, O8, O9, O10). The ones that affect design:

- **A boolean and a date value type** (O3, O4). Booleans are the numbers 1
  and 0 and dates are serial numbers. Both work, but a cell cannot show
  `TRUE` or a formatted date without `TEXT`. Either change touches the file
  format and the frontend.
- **Ranges are expanded cell by cell** (O9); fine at today's sizes, slow
  for very large ranges.
- **Two compound-unit converters** with a deliberate difference in how they
  treat rate periods (O8).
