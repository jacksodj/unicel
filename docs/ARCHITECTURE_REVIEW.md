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
| Command layer | 1,680 lines including unit parsing and conversion maths; string errors; `unwrap()` on every lock | Orchestration only; typed errors; no panics on locks; the rules are in `core` |
| Excel export | One 1,835-line file rewriting formula text with string matching | `translate` / `plan` / `write`, with an invariant checked for every formula |
| Tests | Example-based Rust tests only; no frontend tests | 905 Rust tests, including five property-based suites and LibreOffice recalculation of the export; 76 frontend tests |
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

## Second pass: the layers around the engine

A read-only review of the code the first pass had not touched (the MCP
server, the app shell and commands, the workbook model, the file format,
the frontend, CI) found 30 issues. Those that could lose data, show wrong
values or mislead a client are fixed, as are most of the rest; what is
left is listed under "What remains".

### Fixed

**Workbook integrity** (`core/workbook`, `commands`):
- Named ranges did not follow their cells. Inserting or deleting a row or
  column left a name pointing at a different cell, and deleting a sheet
  left names pointing at the wrong sheet. Structural edits are now
  `Workbook` operations that move names with their cells.
- After loading a file, formulas that used a name were not recalculated
  when the named cell changed, and a name's formulas on other sheets were
  only refreshed when the user switched to them. Dependencies on names are
  rebuilt after load and after any name change, and `recalculate_all`
  replaces the commands' habit of switching the active sheet to do
  per-sheet work.
- Sheet names could repeat; creating a name silently overwrote an existing
  one; renaming a name in the UI was delete-then-create and could lose it.
  Names are unique (ignoring case), `create_named_range` refuses an
  existing name, and `rename_named_range` is atomic.
- The "unsaved changes" flag was wrong in both directions.

**File format** (`formats/json.rs`):
- Loading silently dropped anything it could not read (bad addresses,
  circular formulas, names with a bad sheet), and the next save made the
  loss permanent. Loading now returns warnings and keeps a bad formula as
  its text; the commands expose them through `get_load_warnings`.
- Saving wrote straight over the user's file, so a crash part-way through
  truncated the only copy. It now writes a temporary file and renames it.
- The version check was an exact string match, so any version bump would
  have rejected every existing file. It now compares major versions.

**MCP server** (`mcp/`):
- A formula written through MCP was stored but never evaluated, dependents
  went stale, and nothing could be saved, while the tool reported success.
  Writes now recalculate, a `save_workbook` tool exists, and the write
  tools say that changes are in memory until it is called.
- Four advertised tools were stubs and every tool ignored its `sheet_name`
  argument. `read_range` and `write_range` are implemented, the two that
  need features the engine lacks are no longer advertised, and
  `sheet_name` selects the sheet.
- Conversions went around the engine (`USD/hr` to `USD/month` failed
  although `CONVERT` handles it); cell JSON was built in two places with
  different shapes; the unit list was hard-coded twice; protocol
  notifications were answered; field names were not the protocol's
  (`is_error` instead of `isError`, so clients did not see tool errors as
  errors). One serialisation module, the library's own unit list, typed
  arguments, and a protocol-level test now cover these.

**Command layer** (`commands/`): every command returned a bare string as
its error and took its locks with `unwrap()`, so the UI could not tell
failures apart and one panic made every later command panic. Commands now
return a typed error with a stable kind, a poisoned lock is an error, and
file writes happen outside the workbook lock. Display mode and unit
preferences, which lived in application state and were lost on restart,
are saved with the workbook; the currency rates the UI lets users edit now
affect display.

**Frontend** (`src/`): cancelling a cell edit erased the cell (data loss);
fixed. There was no lint configuration and no tests; there are now both
(76 tests). The grid has accessibility roles, load warnings are shown, and
the unsaved-changes mark comes from the backend.

**Hygiene**: six unused dependencies removed; one version number in three
files, kept in step by a test; strict cell-address parsing (`Sheet2!A1`
used to parse to a nonsense address).

## What remains

Open items are listed with their reasons under "Open questions" in
`docs/DECISIONS.md` (O3, O4, O8 to O11). The ones that affect design:

- **A boolean and a date value type** (O3, O4). Booleans are the numbers 1
  and 0 and dates are serial numbers. Both work, but a cell cannot show
  `TRUE` or a formatted date without `TEXT`. Either change touches the file
  format and the frontend.
- **Ranges are expanded cell by cell** (O9); fine at today's sizes, slow
  for very large ranges.
- **Two compound-unit converters** with a deliberate difference in how they
  treat rate periods (O8).
- **Whether formulas follow the user's currency rates** (D37). Display
  does; formula arithmetic uses the library's fixed rates.
- **The frontend still re-implements display rules** (O11): number and
  currency formatting and the unit lists. Two components hold nearly all
  UI state, and the grid's key handling listens on `document`.
- **"Active sheet" is still how most commands choose a sheet** (O11).
- **CI** lints Rust without `--all-targets`; that needs a workflow change
  this work could not push (O10). The frontend's lint and tests do run in
  CI, through the build (D41).
