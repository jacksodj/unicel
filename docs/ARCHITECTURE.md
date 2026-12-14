# Architecture

How the Rust side of Unicel is put together: the crates, what each one
promises, the contracts between them, and the recipes for the common
changes. Read this before changing the calculation engine, the commands or
the platform code. The design spec in `requirements/` says what the product
should do; this file says how the code is arranged to do it. Decision D58
in `docs/DECISIONS.md` records why it is arranged this way.

## Crates

```
  React frontend (src/)              AI client (Claude Desktop, an IDE, ...)
        │ invoke('set_cell', ...)          │ JSON-RPC over stdio
        ▼                                  ▼
  src-tauri/           Tauri shell    crates/unicel-mcp/      MCP server
  package unicel       commands!,     lib unicel_mcp,
  lib unicel_lib       builder,       bin unicel-mcp-server
        │              platform/           │
        │ AppState methods, DTOs,          │
        │ CommandError                     │
        ▼                                  │
  crates/unicel-app/   application         │
  lib unicel_app       layer               │
        │                                  │
        ▼                                  ▼
  crates/unicel-core/  the engine: units, formulas, sheets, workbooks,
  lib unicel_core      .usheet files, Excel export
```

Dependencies point down the picture and nowhere else:

| Crate | May depend on | Must never depend on |
| --- | --- | --- |
| `unicel-core` | third-party libraries only | Tauri, any UI or platform API, any other Unicel crate |
| `unicel-app` | `unicel-core` | Tauri, any platform API, `unicel-mcp` |
| `unicel-mcp` | `unicel-core` | Tauri, `unicel-app`, the shell |
| `unicel` (shell) | `unicel-app` (engine types through its re-exports) | `unicel-core` or `unicel-mcp` directly |

`tools/tauri-options-daemon` is a helper for the Xcode Cloud build and
depends on none of them.

### The workspace

The Cargo workspace root is `src-tauri/Cargo.toml`, which holds the shared
`[workspace.package]` (version, edition, licence, authors, repository) and
`[workspace.dependencies]`; every crate inherits them. It is there, not at
the repository root, because CI and Tauri address that manifest
(`cargo test --manifest-path=./src-tauri/Cargo.toml`): only a workspace
root selects every default member, so the same command covers all four
product crates. Build output stays in the top-level `target/`
(`.cargo/config.toml`). Run cargo from `src-tauri/`, or from anywhere with
`--manifest-path=src-tauri/Cargo.toml`.

### `unicel-core`: the engine

Units, the formula language and its function library, sheets, workbooks,
display conversion, and the file formats (`formats::json` for `.usheet`,
`formats::excel` for the one-way export). It promises:

- every value is a number with a unit; display conversion never changes
  what is stored;
- no I/O outside `formats`, and none there beyond the path it is given;
- no panics on user input: a `Result::Err` or a cell error instead.

Its public modules are the engine's API, used by `unicel-app`,
`unicel-mcp`, the tests and the examples. The contracts between its modules
are below ("Contracts"). Its tests are in `crates/unicel-core/tests/` (one
file per topic, with the `excel_support` and `prop_support` helpers) and
beside the code; the Rust examples that generate and exercise workbooks are
in `crates/unicel-core/examples/`.

### `unicel-app`: the application layer

Everything a shell does with an open document, with no Tauri types in its
API. Its contract with the frontend is one struct, `AppState`, with one
public method per operation, named after the Tauri command that calls it
(`create_workbook`, `set_cell`, `undo`, ...; `src/operations.rs`), taking
and returning plain data:

- the DTOs (`CellData`, `CellValueData`, `WorkbookInfo`, `NamedRangeInfo`,
  `HistoryState`, `BugReportPayload`) and a few engine types it re-exports
  (`UnitPreferences`, `UnitGroup`, `LoadWarning`, `Workbook`, ...);
- `CommandError` with a stable `ErrorKind` for every failure, serialised as
  `{ "kind": "<snake_case>", "message": "<text>" }` (`src/error.rs`).

Two lists need no document and are free functions: `list_units` and
`example_workbooks`. `bug_report` builds the bug report e-mail from parts
the shell supplies.

`AppState` keeps the workbook, its file, its load warnings and its undo
history behind one lock (`src/state.rs` has the locking rules); every change
to content or structure goes through `edit_workbook`, the one place undo
steps are recorded (D45); a save marks the workbook saved only if nothing
changed it meanwhile (D36). The one platform hook is the path a workbook is
loaded from: the shell passes a `PreparePath` to
`AppState::with_path_preparer` (iOS copies outside files into the app's
sandbox first).

The DTO field names and enum strings are fixed by `src/api/dto-contract.json`:
`crates/unicel-app/tests/dto_contract.rs` checks the Rust side and a Vitest
test the TypeScript side. After an intended DTO change, rerun the Rust test
with `UPDATE_DTO_CONTRACT=1` to rewrite the fixture.

### `unicel-mcp`: the MCP server

The Model Context Protocol server (`McpServer`, `ToolHandler`, the tool
definitions and the protocol types) over its own copy of a workbook, and
the `unicel-mcp-server` binary that runs it on stdio
(`cargo build -p unicel-mcp --bin unicel-mcp-server`). It uses the engine
directly, not `unicel-app`: it has no undo, no DTOs and no shell. Being its
own crate, its binary is invisible to Tauri, which bundles only the shell's
binaries. Tools and wire format: `docs/MCP_SERVER.md`.

### The shell (`src-tauri/`)

The Tauri app: `main.rs` (desktop) and the mobile entry point in `lib.rs`
both call `app_builder::run`, which sets up logging, the plugins, the
managed `AppState`, the platform and the command handler. The rest:

| File | Role |
| --- | --- |
| `commands.rs` | Every Tauri command, generated by the `commands!` macro as a one-line call into `AppState` (or, for the three that need the app handle, a function in the shell), and the registration tests. |
| `platform/` | The platform seam (below). |
| `resources.rs` | `get_example_workbook_path`: the platform's copy, the bundled resource, or (development builds) `src-tauri/examples`. |
| `bug_report.rs` | `prepare_bug_report`: package information and log lines into `unicel_app::bug_report`. |
| `log_capture.rs` | The in-memory ring of recent log lines that bug reports carry. |

Also here: `tauri.conf.json`, `capabilities/`, `icons/`, the bundled example
workbooks (`examples/*.usheet`), and `gen/apple/` (the Xcode project). The
crate's package name (`unicel`) and library name (`unicel_lib`) are what
Tauri's build and Xcode step expect; they do not change.

## What is enforced, and where

| Rule | Enforced by |
| --- | --- |
| Dependency directions in the table above | `src-tauri/tests/workspace.rs` (reads `cargo metadata`) |
| Every crate is rustfmt-clean (CI's own `cargo fmt` step sees only the shell) | `src-tauri/tests/workspace.rs` |
| Every command the frontend invokes is registered, and every registered command is invoked or listed as backend-only | `src-tauri/src/commands.rs` tests (reads `src/**/*.ts(x)`) |
| Every public operation in `unicel-app/src/operations.rs` is a registered command | `src-tauri/src/commands.rs` tests |
| A Tauri command has no logic of its own | the `commands!` macro generates every wrapper; a test fails if `#[tauri::command]` appears anywhere else |
| The DTOs match the frontend's types | `crates/unicel-app/tests/dto_contract.rs` and `src/api/dtos.test.ts` |
| Every platform supplies every platform item | the compiler (`Platform` trait) |
| Inside `unicel-core`, `formula` does not depend on `table` | documented only (below) |
| `unicel-core` does no I/O outside `formats` | documented only |

## The platform seam

Everything the app does differently on one platform is behind one trait,
`platform::Platform` (`src-tauri/src/platform/mod.rs`), with one
implementation per platform module, selected by `cfg` as
`platform::Current`. The builder and the commands call `Current` and hold
no `cfg(target_os)` branches.

| Item | Desktop (`desktop.rs`) | iOS (`ios.rs`) |
| --- | --- | --- |
| `NAME` | `std::env::consts::OS` | `"iOS"` |
| `BUG_REPORT_LOG_LINES` | 0 (no capture) | 300 |
| `plugins` | none | the opener plugin (bug reports by e-mail) |
| `initialize` | nothing | create `Documents/Unicel/{Imports,Examples}`, seed the examples |
| `prepare_workbook_path` | the path as given | copy a file from outside the app's folder into `Imports` |
| `import_pending_documents` | nothing | import what waits in `Documents/Inbox` |
| `example_workbook_path` | `None` (use the bundled resource) | the seeded copy, else the bundled file |
| `on_run_event` | nothing | stage files opened with the app and send `ios-open-files` |

One desktop shell serves macOS, Windows and Linux. `ios.rs`'s file
handling is plain Rust over explicit directories, compiled and tested on
every platform; only its `Platform` implementation is iOS-only and is not
compiled by CI.

## How to add a command

1. Write the operation as a public method of `AppState` in
   `crates/unicel-app/src/operations.rs`, named as the command will be,
   taking and returning plain data (a DTO in `dto.rs` if it needs a new
   one) and `Result<_, CommandError>`. Change the workbook only through
   `edit_workbook` (one undo step, with a label) or read it through
   `with_workbook`.
2. Test it in `crates/unicel-app/tests/` (or beside the code). A new DTO
   goes into `dto_contract.rs` and `src/api/dtos.ts`; rerun with
   `UPDATE_DTO_CONTRACT=1`.
3. Add one line to the `state` list of `commands!` in
   `src-tauri/src/commands.rs`: `name(arg: Type, ...) -> Return;`, with the
   method's parameters in the same order.
4. Call it from `src/api/tauri.ts`.

The tests in `commands.rs` fail if step 3 or 4 is missing. A command that
needs the Tauri app handle goes in the `shell` list with
`=> function`, and the function lives in the shell.

## How to add a formula function

1. Pick the file for its category under
   `crates/unicel-core/src/formula/functions/` (or add one and call its
   `register` from `FunctionRegistry::standard`).
2. Write the body as `fn(&CallScope, &[Expr]) -> Result<EvalResult, EvalError>`.
   Use `scope.number`, `scope.numbers`, `scope.values` and
   `scope.arithmetic()` rather than re-implementing conversion.
3. Register it with a complete `FunctionSpec`, including the unit rule and
   the Excel export mode.
4. Add tests: a unit test beside the code or a file under
   `crates/unicel-core/tests/`.
5. Regenerate the catalogue (a test fails until you do):
   `cd src-tauri && cargo run -p unicel-core --example function_catalog > ../docs/FUNCTIONS.md`.
6. Extend `formula.pest` only if the function needs new syntax.

The evaluator, the sheet, `unicel-app` and the shell do not change.

## How to add a platform (Android)

Android is not built; the seam is ready for it, and adding it touches only
`src-tauri/`:

1. `tauri android init` creates `src-tauri/gen/android`.
2. Add `src-tauri/src/platform/android.rs` with a unit struct implementing
   `Platform` (where workbooks live, whether to capture logs, which plugins;
   the opener plugin is already a dependency and
   `capabilities/mobile.json` already lists Android).
3. In `platform/mod.rs`, declare it with `#[cfg(target_os = "android")]`
   and select it as `Current` the same way. Until then an Android build
   fails there with "cannot find type `Current`".
4. The `mobile_entry_point` in `lib.rs` already serves every mobile
   platform. The frontend's mobile UI (`src/components/mobile/`) decides
   for itself what it shows on a phone.

`unicel-app` and `unicel-core` do not change: they know no platform.

## Inside the engine

Inside `unicel-core`, dependencies run one way:

```
workbook ─▶ table ─▶ formula ─▶ units
                └──▶ cell ────▶ units
address  (used by table, formula and formats)
```

`formula` does not depend on `table`. It sees cells only through the
`EvalContext` trait, which `table::Sheet` implements.

## Modules in `unicel-core`

Paths are under `crates/unicel-core/src/`.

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

## Excel export

`formats/excel/` (in `unicel-core`) turns a workbook into an `.xlsx` that recalculates to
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

Tests (in `crates/unicel-core/tests/`): `excel_fidelity.rs` asserts the invariant for hand-built
workbooks, the example workbooks and every registered function, and that
the important cases really are formulas. `excel_libreoffice.rs`
exports, lets LibreOffice recalculate with cached results off, and compares
every formula cell; it skips with a notice where `soffice` is not installed.
`cargo run -p unicel-core --example excel_check -- <dir>` (from
`src-tauri/`) writes the same workbooks with
an `Excel Check` sheet that reports, in whatever application opens them,
how many formulas differ from Unicel's values (D52): the way to verify in
Excel itself.
`excel_gnumeric.rs` does the same with Gnumeric (`ssconvert`), an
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
