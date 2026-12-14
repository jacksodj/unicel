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

**Superseded by D50.** Booleans are now values of their own.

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

**Decided.** Date functions take and return serial day numbers (1900 date
system), as Excel does internally. Durations that date functions return
(`DAYS`, `DATEDIF`) carry time units. Since D51 a date also displays as a
date.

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

### D22. One unit parser; cell input and display conversion live in core

**Decided.** `commands/workbook.rs` went from 1,680 to 963 lines. Unit
parsing is in `core::units::parser` (strict for formulas, `CONVERT` and MCP;
lenient for typed cells, where an unknown symbol becomes a custom unit),
typed-cell parsing in `core::cell_input`, display conversion in
`core::conversion`. Tauri command names, signatures and DTOs are unchanged.

The duplicate implementations disagreed in places. The more capable reading
was kept in each case; these are the visible changes, for review:
- Formulas, `CONVERT` and MCP now accept exponents and multi-term units
  (`m^2`, `ft^-1`, `kg*m/s^2`, `USD/GB/month`, `1/ft^2`) and long unit names
  (`centimeters`, `Fahrenheit`). `=5m^2` evaluates.
- Everything after the first `/` is denominator: `USD/GB/month` is
  USD per (GB x month).
- A typed `15 $ / ft` is stored as `$/ft` (it used to keep the spaces and
  get meaningless custom dimensions). Typed `kg*m/s^2`, `USD/GB/month` and
  `1/ft^2` get real dimensions instead of custom ones.
- Typed bit and token units (`b`, `bits`, `Kbits`, `tok`, `Mtok`) are
  digital-storage units rather than custom units.
- Display conversion now works for `kg*m/s^2`, `USD/GB/month`, `ft^2*s`,
  `GB/$`, `$/GB*hr` and `m/s*s`, which used to show the stored value.
- With non-default unit preferences, a unit with an exponent before the
  `/` (`ft^2/s`) now converts every term, so metric time = hr shows
  `km^2/hr` where it showed `km^2/s`. Default preferences are unchanged.

*Left for later:* `formats/json.rs` still has its own unit-text parser
(O8); the CGS/MKS defaults sit in the command layer; `UnitLibrary` cannot
list its units, so MCP keeps a hard-coded list.

## Automated reasoning checks

### D23. Property-based checks, and the bugs they found

**Decided.** Five proptest suites under `src-tauri/tests/prop_*.rs` check the
core logic against independent oracles and algebraic laws (about two seconds
in total; `PROPTEST_CASES=N` runs them deeper):
- *Units:* a hand-kept exponent map checks the dimension of every multiply,
  divide and power; conversion round trips, path consistency and ordering.
- *Arithmetic:* the left-unit rule, commutativity, inverses, associativity,
  the fail-soft rule (D19) and when a formula must or must not warn.
- *Parser:* print-then-parse returns the same tree and the same value; no
  input can panic the parser or evaluator; Excel precedence holds.
- *Sheet:* calculation order respects dependencies; incremental
  recalculation equals a full rebuild; cycles are rejected without side
  effects; inserting then deleting a row or column restores the sheet.
- *Functions:* every registered function, with arguments of every kind and
  counts inside and outside its arity, returns a value or an error and never
  panics; a wrong argument count is always an error.

They found nine defects, all fixed with a named regression test:
1. `1 s / 1 min` stayed as `s/min` instead of cancelling; so did
   `1km / 300m`. Units of one dimension now cancel across scales.
2. `(5 ft)^2` gave `25 m^2`; a power now keeps the unit's symbols.
3. `1 B*m + 1 B*cm` was reported incompatible.
4. Compound units came out in hash order, so equal units could compare
   unequal and serialise differently.
5. **Conversion data was inconsistent** (behaviour change): month was 30.42
   days by one path and 2,628,000 s by another; GBP to EUR was 1.18 directly
   but 1.27/1.08 through USD. Now month = 365/12 days, quarter = 365/4 days,
   and GBP to EUR is derived from the USD rates.
6. An `OR` node with a text operand errored while the `OR(...)` it prints
   as did not; logical nodes now evaluate through the registered functions.
7. A formula rejected as circular still replaced the cell's dependencies,
   so the cell stopped updating.
8. Inserting or deleting any row or column blanked the value, unit and
   warning of every formula cell.
9. `delete_row`/`delete_column` shifted cells in hash order, so a moved
   cell could overwrite one not yet moved: data loss.

Also fixed while integrating: a currency left after cancellation
(`100$/day * 3day`) lost its currency dimension and would not add to `$5`.

## Excel export

### D24. The export is rebuilt around a fidelity invariant

**Decided.** The exporter was a single 1,800-line file that rewrote formula
text with string matching. It is now `formats/excel/` (translate, plan,
write; see `docs/ARCHITECTURE.md`). Layout, sheet names, the Conversions
sheet and `export_to_excel` are unchanged. What changed for users:
- Unit literals are written as numbers (`5m` was not valid Excel).
- Unicel-only functions (`GT`, `PERCENT`, `CEIL`, ...) are rewritten as
  operators or Excel functions, or exported as values; none can produce
  `#NAME?`.
- Brackets follow precedence (`=10-(2+3)` used to export as `10-2+3`).
- Adding, subtracting and comparing compatible units in different scales
  now carries the conversion factor; so does cancellation across scales.
- `CONVERT` is translated from the formula tree, temperature included.
- Named ranges become Excel names.
- Text joining exports as `&` (it used to be `CONCATENATE`).
- A formula Excel cannot reproduce is exported as its value, in orange,
  with the reason on the metadata sheet.

*Judgement calls, for review:*
- Booleans are exported as `(x)*1` so they show as 1 or 0, as Unicel does.
- A cell where Unicel shows an error keeps its formula only for `#DIV/0!`
  and `#N/A`; other errors export as values, because Excel often computes
  a number where Unicel refuses (text in arithmetic, for example).
- A TRUE/FALSE argument to a non-logical function, and a lookup whose
  range would need converting, are exported as values.
- `ROUNDUP`, `ROUNDDOWN` and other calls whose arguments are in different
  units are exported as formulas only when the planner can prove the
  result; otherwise as values.

**Results.** The four example workbooks export 101 of 101 formulas as
formulas. A workbook written to exercise every case exports 88 formulas and
9 values. Across all 158 functions with deliberately awkward arguments,
1,713 of 3,080 calls export as formulas. LibreOffice 24.2, recalculating
with cached results off, agrees on every formula in the first two sets
(189 cells) and on all but 21 of the 1,713; those 21 are listed with their
reasons in `tests/excel_libreoffice.rs` (random numbers, `XLOOKUP` missing
from LibreOffice, two-digit years, fractional `TIME` arguments, the order
of tied modes, and rounding noise near 1e-9 in `PPMT`).

*Not verified:* the export has not been opened in Microsoft Excel itself.
`DATEDIF`, `IRR` and `RATE` are translated but the generic test arguments
never give them valid input, so they are covered only by their own tests.

### D25. Engine corrections that the export comparison exposed

**Decided.**
- `COUNT` counted text arguments; it now counts numbers only.
- `DAYS` dropped the time of day; numbers are now subtracted as they are
  (`DAYS(3, 2.5)` is half a day), and a date given as text is a whole
  date, as in Excel.
- `ISODD` was not treated as a TRUE/FALSE function by the exporter.

### D26. Dates use Excel's 1900 date system exactly

**Decided.** The date functions counted real days from 1899-12-30, which
put serials 1 to 59 one day off Excel, while `TEXT` already reproduced
Excel. Both now use Excel's numbering, including its fictitious
1900-02-29 (serial 60): `DATE(1900,1,1)` is 1, `DATE(1900,2,29)` is 60,
`DAY(60)` is 29, and `WEEKDAY` counts from the serial as Excel does.
Nothing changes from 1900-03-01 on. LibreOffice, which counts real days,
differs below serial 61; the export test lists that as understood.

### D27. An error keeps its kind in the cells that refer to it

**Decided.** A cell in error now remembers its Excel error code (set by
recalculation, not saved to files; a loaded workbook is recalculated). A
formula that refers to a `#N/A` cell is `#N/A` and one that refers to a
`#DIV/0!` cell is `#DIV/0!`, as in Excel, where both used to become a
generic error. `ISNA`, `ISERR` and `IFNA` across cells no longer rely on
matching message text.

### D28. Numbers joined to text read as Excel writes them

**Decided.** Text made from a number uses 15 significant digits
(`"" & (0.1 + 0.2)` is `0.3`), and a percentage reads `15%`.

### D29. Unit-layer corrections

**Decided.**
- Token counts (`Tok`, `MTok`) are their own dimension. They used to be
  filed under digital storage, which made them "compatible" with bytes
  although no conversion exists.
- Loading a `.usheet` uses the engine's unit parser, so a unit read from a
  file is the same unit as one typed into a cell. The loader's own table is
  gone.
- The search for a multi-step conversion now visits units in a fixed
  order, so a result cannot differ in its last digits between runs.

### D30. Deleted references are errors, and ranges shrink

**Decided.** Deleting a row or column used to rewrite a reference to it
as the text `"#REF!"`, so `=A1 + A2` with row 2 deleted joined text
instead of failing. `#REF!` is now part of the formula language: it
prints and parses as `#REF!` and evaluating it is a reference error. A
range no longer breaks when a row or column at its edge is deleted; it
shrinks, as in Excel (`SUM(A1:A3)` with row 3 deleted is `SUM(A1:A2)`).
Only a range that lay entirely in the deleted row or column becomes
`#REF!`.

### D31. Build hygiene

**Decided.**
- Removed six dependencies that nothing used: `rusqlite` (which compiled a
  bundled SQLite), `reqwest`, `tokio`, `uuid`, `indexmap` and `anyhow`.
  The lockfile lost about 400 lines. *To reverse:* restore the lines in
  the two `Cargo.toml` files.
- The Cargo workspace version was 0.4.2 while `package.json` and
  `tauri.conf.json` said 0.5.1, so saved files and the MCP server reported
  the older number. All three are 0.5.1, and
  `tests/version_consistency.rs` fails if they drift. A release must bump
  the workspace `Cargo.toml` too.
- The repository URL in `Cargo.toml` and the clone and issue links in the
  user guide and demo script point at `jacksodj/unicel`.

## Workbook, file format and MCP server

### D32. Structural edits, names and recalculation belong to the workbook

**Decided.** Inserting and deleting rows and columns are `Workbook`
operations (`apply_structural_edit` and six wrappers); the commands call
them. They move named ranges with their cells, rebuild dependencies and
recalculate every sheet. `Workbook::set_cell`, `recalculate_all` and
`rebuild_dependencies` are the entry points for edits and loads. Existing
command names, arguments and DTOs are unchanged; `get_load_warnings` and
`rename_named_range` are new.

*Behaviour changes, for review:*
- A name whose cell is deleted is removed.
- Sheet names must be unique, ignoring case; `add_sheet` picks the next
  free default name.
- Creating a name that exists is an error (the UI's create used to
  overwrite). A cell label that already names a different cell is an
  error; it used to move the name silently.
- Removing or renaming a name recalculates, so formulas that used the old
  name show an error. Renaming does not rewrite formulas that use the
  name.
- Zero, negative and non-finite currency rates are rejected.

### D33. Loading reports what it could not read; saving is atomic

**Decided.** `to_workbook_with_warnings` returns the workbook and a list
of warnings; a formula that is circular or does not parse is kept as its
text and shows an error instead of being dropped. Saving writes a
temporary file in the same directory, syncs it and renames it over the
target. The format version is compared by major number (a newer minor
loads with a warning). `created_at` is preserved across saves. All four
example workbooks load without warnings and round-trip unchanged
(`tests/file_roundtrip.rs`). Nothing in the UI shows load warnings yet.

### D34. The MCP server evaluates, saves and tells the truth

**Decided.** See `docs/MCP_SERVER.md` for the tool list and shapes.
*Wire-format changes, for review:*
- Protocol field names are camelCase as MCP specifies (`isError`,
  `mimeType`, `listChanged`).
- `dimension` is a stable name (`Length`, `Length/Time`, `Length^2`)
  where it was Rust debug text (`Simple(Length)`).
- `write_cell` parses text as the app does (`"5 m"` is five metres),
  recalculates, and returns the cell and `saved: false`.
- `write_range` takes `range` and `values`. `query_table` and
  `append_row`, which were stubs, are no longer advertised.
- `convert_value` and `get_conversion_rate` use the engine's conversion;
  a temperature conversion returns a formula instead of a single rate.
- Unknown arguments are rejected; "not initialized" is error -32600.
- The standalone server refuses to start on a file it cannot read (it
  used to fall back to an empty workbook, which a save could then write
  over the file).

*Not done:* the standalone binary is still not a declared Cargo target
(the `[[bin]]` block in `src-tauri/Cargo.toml` is commented out), so
`cargo build` does not produce `unicel-mcp-server`. Its source is compiled
by `tests/mcp_protocol.rs`, so it cannot rot. Enabling the target may
affect how Tauri bundles the app, which is why it is left for the owner.

### D35. Cell addresses are parsed strictly

**Decided.** `CellAddr::parse` accepted any text that contained letters
and digits (`1A`, `A1B2`, `Sheet2!A1`). It now accepts column letters
followed by a row of 1 or more, each optionally preceded by `$`.

### D36. Commands return typed errors and never panic on a lock

**Decided.** Every command returns `CommandError`, which reaches the
frontend as `{ "kind": "<snake_case>", "message": "<text>" }`. The kinds
are `no_workbook`, `invalid_address`, `invalid_input`,
`circular_reference`, `name_exists`, `name_not_found`, `sheet_exists`,
`sheet_not_found`, `io`, `file_format`, `export` and `internal`
(`commands/error.rs` has the table; `tests/command_errors.rs` pins the
JSON of each). Message text is what users saw before. The frontend reads
either shape through `src/api/errors.ts`.

The workbook, its file path and its load warnings sit behind one lock, so
they change together. A poisoned lock is an `internal` error instead of a
panic, and New or Open clears it. Saving and exporting build their output
under the lock and write the file after releasing it; a save clears the
unsaved-changes flag only if nothing changed meanwhile
(`Workbook::revision`).

### D37. Preferences are saved with the workbook

**Decided.** Display mode and unit preferences (including currency rates)
moved from application state into `WorkbookSettings` and are written to
`.usheet` under `settings.unit_preferences`. Older files load with the
defaults; the format version is unchanged.

*Behaviour changes, for review:*
- Preferences reset on New and follow the file on Open; changing the
  display mode marks the workbook unsaved; the preference commands fail
  with `no_workbook` when nothing is open.
- **Currency rates now do something, for display only.** A rate set in the
  preferences dialog is used when a value is shown in another currency.
  Formula arithmetic used the unit library's fixed rates until the owner
  decided otherwise (D57).
- The default EUR and GBP rates changed from 0.92 and 0.79 to the
  library's own (1/1.08 and 1/1.27), so what is displayed out of the box
  did not change.

### D38. Frontend baseline

**Decided.**
- **Cancelling an edit erased the cell** (data loss, found in review).
  Pressing Escape in a cell editor sent an empty value to the backend,
  which stores that as an empty cell. Cancelling now only leaves edit
  mode. Clearing a cell on purpose (delete the text, press Enter) still
  works.
- ESLint has a configuration and passes with no warnings; there are 76
  frontend tests where there were none (`npm run test`).
- One typed cell model; backend errors read through one helper; seven
  uncalled API wrappers, three unused types and two unused dependencies
  (`zustand`, `@tauri-apps/plugin-shell`) removed.
- The grid and dialogs have ARIA roles and labels, the grid is reachable
  with Tab, and toasts are announced.
- Opening a file shows what loading could not read (D33); the
  unsaved-changes mark comes from the backend, so resizing a column or
  editing names now shows it; renaming a name is one atomic call; the
  display-mode toggle follows the opened file.

### D39. The export does not depend on which application opens it

**Decided.** The all-functions comparison with LibreOffice used to pass
with a list of excused differences. Each was a case where spreadsheet
applications themselves disagree, so the export now avoids them:
- `XLOOKUP` (exact match, first to last) is written as
  `INDEX(..., MATCH(..., 0))`, wrapped in `IFNA` when it has a fallback.
  Only the newest Excel has `XLOOKUP`; LibreOffice 24 and Excel 2019 do
  not. Other match or search modes export as values.
- `DATE` with a year below 1900 is written with the 1900 added (Excel adds
  it; LibreOffice reads a two-digit year as 19xx or 20xx). A month or day
  beyond 32,767 exports as a value.
- `TIME` with fractional arguments wraps them in `TRUNC` (Excel drops the
  fraction; LibreOffice carries it over).
- A date function given a date before 1 March 1900, and `MODE` when
  several values tie, export as values.
- Clock and random-number formulas are not compared at all.

LibreOffice now agrees on every exported formula, with no exceptions:
141 in the example workbooks, 89 in the fidelity workbook, 26 with
realistic dates and money, and 1,668 across all 158 functions with
deliberately awkward arguments. Numbers must agree to nine significant
digits, or to 1e-8 for results that are zero but for rounding.

### D40. One set of example workbooks

**Decided.** The app bundles `src-tauri/examples/*.usheet`; the top-level
`examples/` folder held older copies of four of them (three had drifted:
rates stored as `USD` where the bundled files say `USD/GB` or `$/ft`) and
lacked the tutorial. The bundled files are canonical: the top-level folder
now holds identical copies, a test fails if they differ, the tests read
the bundled folder (so all five are covered), and the stray tracked
`.backup` file is removed. *To reverse:* restore the old files from git
history.

### D41. The build runs the frontend's lint and tests

**Decided.** `npm run build` now runs `npm run check` (ESLint and the
Vitest suite) first, through an npm `prebuild` script. CI already runs
`npm run build` on all three platforms, so the frontend's lint and tests
are enforced there without a workflow change. A release build takes about
fifteen seconds longer. *To reverse:* delete the `prebuild` line in
`package.json`.

### D42. What a cell displays and what a formula computes agree

**Decided.** Display conversion (`core::conversion`) and formula
arithmetic (`Arithmetic`) are separate code paths. A new test
(`tests/conversion_agreement.rs`) converts 25 pairs of simple and compound
units both ways through both paths and requires the same number. It found
two defects, both fixed:
- **The unit library's two directions were not inverses.** Metres to feet
  was stored as 3.28084 while feet to metres was 0.3048, and likewise for
  inches, yards, miles, pounds and ounces, so a result depended on which
  direction a calculation used (a 3-in-a-million difference for pounds).
  The imperial units now use their exact definitions as fractions (1 in =
  0.0254 m, 1 mi = 1609.344 m, 1 lb = 0.45359237 kg) and each direction is
  the exact inverse of the other; a test checks every two-way pair.
  *Behaviour change:* converted values move in about the sixth significant
  digit (`1 mi` is 1.609344 km where it was 1.60934 km).
- **Formula arithmetic could not convert a unit with two denominators.**
  `USD/GB/month + USD/GB/hr` failed soft as "incompatible" although
  display converted it. Unit text is now split the way the unit parser
  reads it (everything after the first `/` is denominator).

This also settles the first item of O8: the rate periods the display code
hard-codes (a month is 730 hours, a year 8,760) are the library's own
values now, so the two converters no longer differ on purpose.

### D43. Display rules live in the backend; commands name their sheet

**Decided.**
- Each cell's DTO carries `display_text` and `edit_text`, computed in
  `core::display`. The TypeScript formatting module is gone, with its
  tests moved to Rust case by case.
- "A bare number typed over a cell keeps the cell's unit" is decided by
  `set_cell` (`core::cell_input`), not by a regular expression in the UI.
- The preferences dialog gets its unit lists from a `list_units` command
  and applies CGS/MKS through the backend. The named-ranges dialog shows
  the backend's validation errors instead of its own.
- The cell, structure and size commands take an optional `sheet_index`;
  the frontend passes the sheet it is showing.
- The grid ignores keys typed in the formula bar, a dialog or a menu.

*Behaviour changes, for review:*
- **Backspace in the formula bar cleared the selected cell** (data loss).
  Fixed.
- Money formatting applies to every currency the workbook knows, not six
  hard-coded ones (`1,000.00 JPY` where it was `1000 JPY`).
- A percentage opens in the editor as `7%`, not `7.000000000000001%`.
- The editor shows a unit as it is stored (`3 ft^2`), where it used to
  show the formatted form (`3 ft²`), which did not read back as the same
  unit when committed unchanged. The grid still displays `ft²`.
- `.5`, `5.` and `1e3` typed over a unit cell keep the unit. A number
  typed over a formula cell no longer takes the formula result's unit.
- Leaving an untouched edit with Tab or an arrow key writes nothing. Tab
  on a changed edit commits it and moves to the next cell (it used to do
  nothing).
- Choosing CGS or MKS in the preferences dialog applies at once; Cancel
  restores what the dialog opened with.
- The preference dropdowns also offer quarter, bits and tokens.
- Undo and Redo are shown disabled: there is no undo yet, and the buttons
  used to do nothing silently.

### D44. A second independent check of the Excel export: Gnumeric

**Decided.** `tests/excel_gnumeric.rs` exports the fidelity workbook, the
example workbooks, the date and money formulas and every registered
function, has Gnumeric (`ssconvert --recalc`) recalculate them, and
compares every formula cell with Unicel's value, as the LibreOffice test
does. Gnumeric shares no code with LibreOffice, so agreement means three
separate implementations of the formula language give the same numbers.
It skips with a notice where `ssconvert` is not installed.

- Examples (141 formulas), fidelity workbook (89, with and without cached
  results) and date and money formulas (26): every cell agrees.
- All registered functions with awkward arguments: every exported formula
  agrees except 41 cells, in five places where Gnumeric 1.12 does not
  follow Excel and where Unicel and LibreOffice do. The test names each
  rule, matches only that function with that specific Gnumeric answer, and
  asserts the count. The export is not bent to suit these (D53).
- One export change came out of it: the `DATEDIF` unit is written in
  lower case (`"y"`, not `"Y"`). Excel and LibreOffice accept either;
  Gnumeric only lower case.

### D45. Undo and redo by whole-workbook snapshots

**Decided.** Every command that changes the workbook goes through one
helper (`AppState::edit_workbook`), which keeps the workbook as it was
before the change as an undo step. `core::history` holds the two stacks.
- A step is the workbook in its saved-file form, held in memory (the
  workbook itself cannot be copied, because each sheet owns its unit
  library). A step costs 22 KB to 94 KB for the example workbooks; taking
  one takes under 0.2 ms and restoring one a few ms. 100 steps are kept.
- Undoable: cell edits, inserting and deleting rows and columns, adding,
  renaming and deleting sheets, creating, renaming and deleting names,
  column and row sizes, and the preferences saved with the workbook. Not
  undoable: open, new, save, export and switching sheets. Open and New
  clear the history; Save keeps it.
- Undo or redo always marks the workbook unsaved, even straight after a
  save (the simple rule that is never wrong).
- Ctrl/Cmd+Z and Ctrl/Cmd+Y (or Shift+Z) work from the grid. In the cell
  editor, the formula bar, other text fields and dialogs they are left to
  the browser's own text undo.
- **A command that fails part-way is rolled back.** A labelled cell whose
  name turned out to be circular used to leave its write behind.
- A formula cell that becomes an error no longer keeps the unit of its
  last good value (found by the undo tests: the unit vanished on the next
  load).
- The delete-sheet prompt no longer says the deletion cannot be undone.

*Trade-off, for review:* snapshots are simple and exact but copy the whole
workbook per step. For workbooks far larger than the examples (tens of
thousands of cells) a per-change record would use less memory; nothing
else would need to change, since commands only see `edit_workbook`.

### D46. Ranges are read sparsely and depended on as rectangles

**Decided** (closes the last part of O9).
- `EvalContext::range` lists only the cells in the rectangle that hold
  something, in row order; anything not listed is blank. `Sheet` keeps an
  ordered index of occupied positions to answer that without visiting
  empty addresses.
- `Grid` (what lookups and criteria functions receive) is sparse: its
  size plus the occupied entries. Functions that count blanks do it by
  arithmetic (area minus occupied).
- The dependency graph records one rectangle per range instead of one
  edge per cell (which is how D6 had fixed edits inside a range). Edits
  inside a range, cells created later inside it, calculation order and
  circular references (a formula inside its own range) all still hold and
  are covered by the property tests.
- Measured in a debug build: `SUM(A1:ZZ9999)` over 30 cells took 48 s to
  enter and 14 s to recalculate; `SUM(A1:ZZZ9999)` now takes about 0.1 ms.
  2,000 formulas each over a 1,000-row column: entering 11.2 s to 0.08 s;
  recalculating all of them after one edit 5.5 s to 2.7 s (each formula
  still re-reads its 1,000 cells; that part is not changed).
- No results, units, warnings or orderings change.

### D47. The frontend is composed of hooks; command types are checked against Rust

**Decided** (closes most of O11). No behaviour change; the existing
frontend tests pass unedited.
- `Spreadsheet.tsx` (1,042 lines to 215) and `Grid.tsx` (830 to 333) now
  compose hooks under `src/hooks/` and small components, each owning one
  responsibility (file operations, the workbook view, sheets, selection
  and editing, the name box, history, preferences, structure edits,
  shortcuts; grid sizing, selection, keyboard and the cell editor). Hooks
  use each other only through what they return.
- Command DTO types live in `src/api/dtos.ts`. A fixture
  (`src/api/dto-contract.json`) lists every DTO's fields and every enum's
  strings; `tests/dto_contract.rs` checks the Rust side against it and a
  Vitest test checks the TypeScript side, so a field added on one side
  only fails a test that says which side to update.
- Two UI checks that only repeated backend rules are gone ("cannot delete
  the last sheet", "enter both name and address"); the backend's typed
  error is shown instead, under the field it concerns.

### D48. One unit conversion service

**Decided** (closes O8). `core::units::Converter` is the only code that
converts a value between units. Display, formula arithmetic, `CONVERT`,
unit cancellation, the MCP tools and the Excel export all call it; the
separate display converter, its table of period lengths and the two
compound-unit fallbacks are deleted.
- Currency rates are an explicit parameter (`RateSource`). Display passes
  the workbook's rates and formulas the library's fixed ones, as before.
  Making formulas follow the workbook's rates is now a one-line choice in
  `formula_converter` (plus passing the preferences to recalculation);
  that question stays open for the owner (D37).
- Checked before the old code was removed: about 2,450 unit pairs gave
  bit-identical results on display, `CONVERT` and MCP; formula alignment
  of some compound units moved by at most 5 units in the last place.

*Behaviour changes, for review* (each is a conversion that used to fail on
one path and work on another):
- `$`, `€` and `£` are the same currency as `USD`, `EUR`, `GBP` in
  formulas: `$15 + USD 100` is `115 $`, where it used to warn and drop
  the unit.
- `CONVERT` handles every compound unit that `+` could already align
  (`kg*m/s^2` to `lb*ft/s^2`).
- A unit written in a different order or shape converts on display and in
  the MCP tools too.
- **A temperature inside a compound unit converts by the size of the
  degree only**: `1 C/s` is `1.8 F/s`. It used to apply the 32-degree
  offset (33.8 F/s), on display and in formulas alike. A plain
  temperature still converts with its offset (`0 C` is `32 F`).

### D49. References to other sheets

**Decided** (closes the rest of O11 except the currency-rate question).
`Sheet2!A1` and `'My Sheet'!A1:B3`, in Excel's syntax.
- The workbook keeps one dependency graph over every formula on every
  sheet, so calculation order and circular references are worked out once,
  across sheets, ranges and names. The existing graph code is reused,
  generic over what a node is. Names are edges in that graph, so the old
  "repeat until it settles" passes are gone and a cycle through names on
  different sheets is refused up front.
- Sheet names match ignoring case. A name is printed in quotes unless it
  is a plain identifier that could not be read as a cell or TRUE/FALSE.
- A reference to a missing sheet is stored and shows `#REF!`; it connects
  when a sheet of that name appears. Deleting a sheet turns references to
  it into `#REF!` for good. Renaming rewrites them.
- Inserting or deleting rows and columns adjusts references to that sheet
  from every sheet (D30's rules).
- Excel export writes the reference in Excel's syntax on the target
  sheet's exported columns. LibreOffice and Gnumeric recalculate the
  cross-sheet test workbook to Unicel's values. A reference to a sheet
  whose name contains an apostrophe is exported as a value, because
  Gnumeric cannot read Excel's doubled-apostrophe form.
- Whole-column references (`A:A`) remain outside the grammar.

*Behaviour changes, for review:*
- A workbook saved with a circular chain of names across sheets now loads
  with a warning and shows a circular-reference error in one cell; it
  used to settle on whatever the last pass gave.
- Writes through the MCP server recalculate other sheets and refuse
  cross-sheet cycles, as the app's own edits do.
- After a column-width or row-height change, the next edit re-reads every
  formula once to rebuild the graph (a cost, not a result change).

### D50. Booleans are values of their own, following Excel

**Decided** (closes O3, supersedes D15). `TRUE`, `FALSE`, comparisons,
`AND`/`OR`/`NOT`/`XOR`, the `IS…` functions and `EXACT` return a boolean
with no unit. A cell shows `TRUE` or `FALSE`. The rules are Excel's:
- In arithmetic a boolean is 1 or 0 (`TRUE+1` is 2, `(A1>B1)*5 m`).
- Ordering is numbers, then text, then booleans: `TRUE>5` is TRUE and
  `TRUE=1` is FALSE.
- `SUM`, `AVERAGE`, `MIN`, `MAX`, `COUNT` and the like skip booleans found
  in a range or cell reference but count one typed as an argument.
  `COUNTA` counts them.
- Lookups and criteria match a boolean only with a boolean. Text functions
  see `"TRUE"`/`"FALSE"`.
- Unit comparisons still convert first (`1 m > 50 cm` is TRUE) and still
  error across dimensions.
- Typing `TRUE` or `false` in a cell enters a boolean.
- File format 1.1 adds a boolean cell value. Version 1.0 files load and
  save back unchanged. **A file that contains a boolean cell cannot be
  opened by an older build** (it rejects the unknown value type).
- Excel export writes booleans as booleans and no longer wraps results in
  `*1`. A boolean reaching a text function, an aggregate, a lookup or a
  comparison with a number or text is still exported as a value: Excel
  agrees with Unicel there, but LibreOffice treats booleans as 1 and 0 and
  Gnumeric skips booleans typed into aggregates, so the formula would not
  be portable (D39). 72 of the awkward-argument test calls moved from
  value to formula and 4 the other way.
- `ISLOGICAL` is new (159 functions in all; see `docs/FUNCTIONS.md`).

*Behaviour changes, for review:*
- Every comparison or logical result shows `TRUE`/`FALSE` where it showed
  `1`/`0`; `IF` without an else shows `FALSE`.
- **Sums, counts and averages over cells that hold comparison results now
  skip them**, as Excel does. A workbook that added up a column of `=A1>5`
  results gets 0 where it got the count; use `COUNTIF` or `--`-style
  arithmetic (`=(A1>5)*1`) for that.
- `ISNUMBER(TRUE)` is FALSE; `COUNTIF(range, TRUE)` and `MATCH(TRUE, …)`
  no longer match the number 1; `SUMPRODUCT(A1:A3>0)` is 0;
  concatenating a boolean gives `TRUE`, not `1`.
- `AND`/`OR` accept ranges and evaluate every argument, so
  `AND(FALSE, 1/0)` is `#DIV/0!` (Excel does not short-circuit either).
- Typed `TRUE`/`FALSE` used to be text.

### D51. Dates display as dates: a format on the number, as in Excel

**Decided** (closes O4). A date is still a serial number (D18, D26). A cell
or result can carry one of four display formats: General, Date
(`yyyy-mm-dd`), DateTime, Time. This was chosen over a separate date type
or a `date` unit because it is what Excel does, it leaves arithmetic and
the export untouched, and it is a small additive field in the file.
- `DATE`, `TODAY`, `EDATE`, `EOMONTH` give Date; `NOW` DateTime; `TIME`
  Time.
- A reference to a date cell is a date. Date plus or minus a plain number
  or a duration in seconds to days (`3 day`, `12 hr`) is a date; date plus
  time is a date-time. Date minus date is a number of days. `IF`, `IFS`,
  `CHOOSE` and `IFERROR` keep the chosen value's format. Everything else,
  including lookups and `MIN`/`MAX`, gives General.
- Typing `2024-01-31`, `2024-01-31 14:30` or `14:30` enters a date or
  time. Only these ISO forms: `1/2` and `3-4` are not dates.
- The editor shows the same ISO text, so a date round-trips. Serial 60
  shows `1900-02-29` (D26). A serial outside the calendar shows as the
  number.
- Stored as `"format": "date"` in file format 1.1; older builds ignore it.
- Excel export writes the matching Excel number format.

*Behaviour changes, for review:*
- `=TODAY()` and the other date functions show a date where they showed a
  serial number.
- Typed ISO dates and `hh:mm` times used to be text.
- `date - 12 hr` is now half a day earlier, with no warning; it used to
  subtract 12 from the serial with a unit warning.

*Not done:* typing a plain number over a date cell gives a plain number
(Excel would keep the date format); lookups returning a date show the
serial.

### D52. A self-checking export, to verify in Microsoft Excel itself

**Decided.** Excel is not available where this work was done, so the
export has been checked by LibreOffice and Gnumeric (D39, D44) but not by
Excel. To make that last check a one-minute job for the owner,
`write_plan_with_check` writes an export whose first sheet, `Excel Check`,
lists every exported formula with Unicel's value beside the value the
opening application computes, marks each `OK` or `FAIL`, and counts the
failures in `B1` (`B3` reads `ALL MATCH` or `DIFFERENCES FOUND`). Formulas
carry no cached results, so the application has to calculate them.

```
cd src-tauri && cargo run -p unicel-core --example excel_check -- <output directory>
```

writes nine workbooks (fidelity, cross-sheet, dates and money, the five
examples, all functions): 2,148 formulas. In each, `B1` should be 0.
- The sheet itself is tested: recalculated by LibreOffice it reports 0
  failures in every workbook, by Gnumeric only the 41 known deviations
  (D53), and a planted wrong value is reported as 1 failure by both.
- Numbers match to nine significant digits (or 1e-8 near zero), the
  tolerance the automated checks use. Clock and random-number formulas and
  text containing control characters are left out.
- If Excel reports a difference, the row names the sheet, cell, Unicel
  formula and exported formula.

### D53. Gnumeric's five differences stay as named exceptions (owner decision)

**Decided by the owner, 13 December 2026: reverted.** For a short time the
export wrote a portable form or the value in the five places where
Gnumeric answers differently from Excel (`FACT` of a fraction, `GCD`/`LCM`
of zero, `MAXIFS`/`MINIFS` with no match, `RANK` of a missing number,
`INDEX` into a single cell). The owner chose to keep those cells as live
formulas: Excel and LibreOffice compute them as Unicel does, and Excel is
the target. The Gnumeric tests excuse exactly those five rules and assert
the count (41 cells of the awkward-argument workbook), as in D44.

At the owner's request each such cell carries a **compatibility note**: a
note on the cell in the exported file, and a `Compatibility:` line on the
metadata sheet, saying which application computes it differently and how
("Gnumeric gives #DIV/0! for MAXIFS or MINIFS when nothing meets the
criteria; Excel gives 0."). The Gnumeric test asserts that every cell it
excuses has one. Gnumeric is treated as the one departing: Excel is the
reference, and LibreOffice agrees with it in all five.

**Confirmed by the owner in Microsoft Excel (13 December 2026):** with
those formulas live again, the all-functions workbook reads 0 differences
of 1,916 formulas, `ALL MATCH`. Excel computes the five cases as Unicel
and LibreOffice do.

### D54. The export checks every formula against Excel's own limits

**Decided**, from the owner's first check in Microsoft Excel (D52): the
all-functions workbook opened with "We found a problem with some content"
and reported differences. The cause was three formulas Unicel, LibreOffice
and Gnumeric accept but Excel refuses to load: `SUM()`, `COUNT()` and
`COUNTA()` with no arguments. Excel removes such a formula when it
"repairs" the file.
- `formats/excel/limits.rs` holds what Excel accepts: the fewest and most
  arguments of every function the export writes, the even/odd rule of the
  `…IFS` family, 255 characters for a text inside a formula, 8,192 for a
  formula, 64 levels of nesting. A formula outside them is exported as its
  value with the reason noted.
- A function name the table does not know is also exported as a value, and
  a test asserts that no test workbook has one, so a new function cannot
  reach Excel unchecked.
- The self-checking workbooks now hold 2,148 formulas.
- Confirmed by the owner: the regenerated workbook opens without the
  repair prompt.

### D55. Three more differences found in Microsoft Excel

**Decided**, from the rows the owner's Excel marked `FAIL` (D52).
- **Excel refuses `TRUE`/`FALSE` in the functions that came from its
  Analysis ToolPak** (`MROUND(TRUE, 3)` is `#VALUE!`, where `ROUND(TRUE,
  0)` is 1). LibreOffice and Gnumeric read the boolean as 1, so nothing
  here had caught it. Unicel now follows Excel: `MROUND`, `QUOTIENT`,
  `GCD`, `LCM`, `RANDBETWEEN`, `EDATE` and `EOMONTH` give an error for a
  boolean argument, typed or read from a cell (`ISEVEN` and `ISODD`
  already did). Since the applications disagree, such a call is exported
  as its value. *Behaviour change:* these calls used to return a number.
- **`TEXT` with something that is not a format code** (`TEXT(3, 2.5)` is
  `23.5` in Excel and `2.5` elsewhere) is exported as its value. A format
  counts as genuine when it is `General` or has a placeholder (`0 # ?` or
  a date letter) and no other digit. Unicel's own result is unchanged.
- **`REPLACE` with a count above 32,767** (the longest text a cell can
  hold) is `#VALUE!` in Excel, where other applications replace to the end
  of the text. Unicel now gives an error too (*behaviour change*), and a
  `REPLACE` with a position or count that large is exported as its value.
  After the first two fixes this was the only row Excel still marked.
- The check sheet gains `B4`, the first differing row, to make the next
  round quicker.
- **Confirmed by the owner in Microsoft Excel (13 December 2026):** the
  all-functions workbook opens without a repair prompt and its check
  sheet reads 0 differences of 1,861 formulas checked, `ALL MATCH`. The
  owner confirmed that the other eight workbooks (fidelity, cross-sheet,
  dates and money, the five examples: 275 formulas) read `ALL MATCH` in
  Excel in the round before; a cell-by-cell comparison shows those eight
  are identical in the final export apart from the check sheet's new `B4`
  row. All nine workbooks, 2,136 formulas, therefore match in Excel.

### D56. Owner decisions of 13 December 2026

Put to the owner one at a time; each answer is the owner's.
- **Formulas follow the workbook's currency rates** (closes the question
  left by D37 and D48). See D57.
- **The user guide's copyright line** reads "© 2025 Dennis J. Licensed
  under MIT OR Apache-2.0." The LICENSE files are unchanged.
- **`package-lock.json` is committed.** Installs are reproducible and the
  `npm audit` step in the PR checks now has something to scan. The audit
  found two critical and one high advisory in the test tooling; upgrading
  `vitest` from 2 to 5 cleared all of them (0 vulnerabilities), with the
  180 frontend tests passing unchanged.
- **Gnumeric's differences stay live formulas, with a note** (D53).

Owner to-dos are tracked as `needs-human` issues, not here
(`docs/agents/issue-tracker.md`).

### D57. Formulas follow the workbook's currency rates (owner decision)

**Decided by the owner, 13 December 2026.** A formula converts between
currencies at the rates saved in the workbook's preferences, exactly as
display does, so a displayed value and a formula over the same cells
always agree. A currency the workbook has no rate for uses the library's
rate, in both.
- The rates reach the evaluator as an explicit parameter
  (`Evaluator::with_rates`, `Arithmetic::with_rates`); the workbook passes
  its preferences. A sheet evaluated on its own keeps the library's rates.
- Changing a rate recalculates every formula on every sheet and is one
  undo step. Loading a file recalculates at the file's rates.
- The Excel export's currency factors are the rates in use, shown on the
  Conversions sheet. The MCP conversion tools answer at the workbook's
  rates.
- With default preferences nothing changes: the default EUR and GBP rates
  are the library's.

**Confirmed by the owner in Microsoft Excel (13 December 2026):** the
user-rates check workbook reads 0 differences of 11 formulas, `ALL MATCH`.

*Behaviour change:* in a workbook where a rate was changed, formulas
mixing currencies now give different results (at EUR 0.5 per dollar,
`=100 EUR + 5 USD` is 102.5 EUR).

*Not done:* JPY, CAD and AUD have default rates in the preferences but are
not units in the library, so neither display nor formulas convert them.

### D58. The Rust side is four crates with enforced contracts (owner decision)

**Decided** (layout by the owner, December 2026; details by the
implementer). Behaviour-preserving restructure: no feature, result or wire
format changes. The single `src-tauri` crate became:

- `crates/unicel-core` (lib `unicel_core`): the engine and the file
  formats (`core/**` and `formats/**`), its tests and the Rust examples.
- `crates/unicel-app` (lib `unicel_app`): the application layer that every
  shell calls. One struct, `AppState`, with one public method per
  operation, named after its Tauri command and taking and returning plain
  data (DTOs, `CommandError`). The `*_impl` free functions are gone; tests
  call the methods. No Tauri types in its API.
- `crates/unicel-mcp` (lib `unicel_mcp`): the MCP server, depending on the
  engine only, with the standalone server as a real `[[bin]]`,
  `unicel-mcp-server`. This closes D34's "not done": Tauri bundles only the
  shell's binaries, so declaring it in its own crate cannot affect the
  app bundle. *Implementer's call, reversible:* fold it back into a module
  of the shell or of `unicel-app` and drop the binary.
- `src-tauri` (package `unicel`, lib `unicel_lib`, names unchanged because
  Tauri's Xcode step and `default-run` use them): only the Tauri shell. One
  desktop shell for macOS, Windows and Linux (owner decision), with
  platform differences behind one trait, `platform::Platform`
  (`desktop.rs`, `ios.rs`), selected by `cfg` as `platform::Current`. The
  builder has no `cfg(target_os)` branches. Android is a documented seam
  (`platform/mod.rs`, `docs/ARCHITECTURE.md`), not built (owner decision).

Decided along the way, for review:
- **The workspace root is `src-tauri/Cargo.toml`, not the repository
  root.** CI runs `cargo test`, `cargo clippy` and `cargo fmt` with
  `--manifest-path=./src-tauri/Cargo.toml`, and the workflow files are not
  to be edited here. Cargo selects every default member only when that
  manifest is the workspace root; from a member it would test the shell
  alone. So the root moved there; the crates name it with
  `package.workspace`, and `.cargo/config.toml` keeps the build output in
  the top-level `target/` (where Xcode Cloud's script and the PR checks'
  cache expect it). `Cargo.lock` moved with it. *Cost:* a bare `cargo`
  command at the repository root finds no manifest; run it in `src-tauri/`
  or pass `--manifest-path`. *To reverse:* move the `[workspace]` table to
  a root `Cargo.toml` and change the CI commands to `--workspace` (one
  word on each of the five cargo lines in `ci.yml` and `pr-checks.yml`).
- **Formatting of every crate is a test.** CI's `cargo fmt
  --manifest-path=./src-tauri/Cargo.toml --check` checks only the shell
  crate (cargo fmt formats the manifest's own package), so
  `src-tauri/tests/workspace.rs` runs `cargo fmt --all --check`. It prints
  a NOTICE and passes where rustfmt is not installed.
- **Contracts that are tests**, listed in `docs/ARCHITECTURE.md`: the
  dependency directions (`src-tauri/tests/workspace.rs`, from `cargo
  metadata`); every frontend `invoke` is a registered command, every
  registered command is invoked or listed as backend-only, every public
  `AppState` operation is registered, and `#[tauri::command]` appears only
  in the `commands!` macro (`src-tauri/src/commands.rs`).
- **The commands are generated** by one `macro_rules!` macro that also
  builds the handler and the list of names, so a wrapper cannot hold logic
  and the builder cannot miss one. `set_cell`'s `keep_unit` branch moved
  into `AppState::set_cell`.
- **The one platform hook in `unicel-app`** is the path a workbook is
  loaded from: `AppState::with_path_preparer` (iOS copies outside files
  into its sandbox). `get_example_workbook_path` and `prepare_bug_report`
  need the Tauri app handle and live in the shell; `bug_report` (the text)
  is in `unicel-app` and takes the platform name as a parameter. Recent-log
  capture moved out of the iOS module into `log_capture.rs`; whether it is
  installed is the platform's `BUG_REPORT_LOG_LINES`.
- **`unicel-app` keeps `rust_xlsxwriter` out:** the Excel error's I/O case
  is `ExcelError::is_io` in the engine.
- **Test data paths.** Engine and application tests read the example
  workbooks from the top-level `examples/` (identical to the bundled
  `src-tauri/examples`, which `tests/version_consistency.rs` checks);
  `date_display.rs` (in `unicel-app`, as it also checks the grid and MCP)
  includes the engine's `excel_support` helpers by path. `unicel-app`'s
  tests use `unicel-mcp` as a dev-dependency for the four grid-versus-MCP
  agreement tests.
- **Left public only for tests:** `AppState::with_workbook_mut` (tests set
  up workbooks directly; operations never need it from outside).
  `AppState::debug_export` is public and not a command: the text
  `export_debug_to_clipboard` copies. The engine's modules stay public:
  `unicel-app`, `unicel-mcp`, the tests and the examples use nearly all of
  them.

### D59. The iOS viewer's scope: view, display modes, preferences, warnings, export (owner decision)

**Decided** (scope by the owner, 14 December 2026; details by the
implementer). iOS stays a read-only viewer, on iPhone and iPad, and gains:
the As Entered display mode (all three modes, as on the desktop), unit
preferences, load warnings, and Export to Excel. Cell editing, undo, sheet
and structure changes, named-range editing and saving stay desktop-only.

Decided along the way, for review:
- **Unit preferences last for the session, not in the file.** The mobile
  sheet uses the desktop's `useUnitPreferencesForm` and panels, so Apply
  calls `update_unit_preferences` as the desktop does: the workbook
  recalculates (D57) and the grid redisplays. The viewer cannot save, so
  the preferences (and the display mode) are lost when the workbook is
  closed, and the sheet says so in one line. *Not built, a cheap option:*
  remember them per file on the device (a small JSON map from the file's
  path in `Documents/Unicel` to its `UnitPreferences` and display mode,
  kept in the app's Application Support folder by the iOS `Platform` and
  applied after `load_workbook`); the file itself would stay untouched.
- **Export goes to a folder, not through a dialog.** A new operation,
  `AppState::export_to_excel_folder` (command `export_to_excel_folder`,
  DTO `ExportedFile`), writes `<workbook name>.xlsx` into the shell's
  export folder (`AppState::with_export_folder`, from the new
  `Platform::export_folder`): `Documents/Unicel/Exports` on iOS, which the
  Files app shows (the Info.plist sets `UIFileSharingEnabled` and
  `LSSupportsOpeningDocumentsInPlace`); `None` on the desktop, which keeps
  its save dialog and `export_to_excel`. The name is the workbook's with
  `/ \ : * ? " < > |` and control characters replaced, trimmed and
  shortened (`unicel_app::excel_file_name`); exporting the same workbook
  again replaces the earlier file rather than piling up copies.
- **No share sheet: the opener plugin cannot do it.** In
  `tauri-plugin-opener` 2.5 on iOS, `openPath` sends the bare path where
  the Swift side expects `{ url, with }`, so it fails, and `openUrl` with a
  `file://` URL goes to `UIApplication.open`, which does not preview or
  share a file in the app's own sandbox. So the viewer stops at "exported
  to Files > On My iPhone > Unicel > Exports", says so, and the Files app
  shares the file. *To add a share sheet:* a small iOS plugin (Swift) that
  presents `UIActivityViewController` (or `UIDocumentInteractionController`
  for a Quick Look preview with a share button) for a file URL, anchored
  to the toolbar button on iPad (a popover needs a `sourceView`), with one
  command and its permission in `capabilities/mobile.json`.
- **The shell tells the frontend its platform.** A plugin with no
  commands runs `window.__UNICEL_PLATFORM__ = "ios"` (or `"desktop"`,
  from `Platform::WEBVIEW_PLATFORM`) before the page's scripts, so the
  first render chooses the right UI: an iPad, whose web view reports a Mac
  user agent, never flashes the desktop UI, and a Mac is never taken for
  an iPad. Within iOS the user agent tells iPhone from iPad. In a plain
  browser (`npm run dev`) the old user-agent guess still applies.
- **The `mobile` capability is enabled.** `tauri.conf.json` listed only
  `default`, and a non-empty list enables only the capabilities named, so
  `opener:default` (in `capabilities/mobile.json`, iOS and Android only)
  was never granted and the bug report's `mailto:` link would have been
  refused. It now lists `["default", "mobile"]`; the desktop is
  unaffected (the capability names only mobile platforms).
- **The bug report address is one constant in the shell**
  (`BUG_REPORT_ADDRESS` in `src-tauri/src/bug_report.rs`), sent to the
  frontend as `BugReportPayload.recipient`. Its value is unchanged.
- **Dead mobile code removed:** `iPadSplitView.tsx`,
  `KeyboardShortcuts.tsx`, `useOrientation.ts` and `utils/deviceDetection.ts`
  (never imported), and `utils/haptics.ts` with every call to it: it used
  `navigator.vibrate`, which WKWebView does not implement, so it did
  nothing on iOS. Real haptics would need a native plugin.

Not verified (the work was done on Linux): any of this on iOS, the
simulator or a device.
### D60. One release workflow for Windows, macOS and iOS (owner decisions)

**Decided by the owner, 14 December 2026:**
- One GitHub Actions run releases a version. It builds Windows and macOS
  into a GitHub release and builds the iOS app (iPhone and iPad) into
  TestFlight. Xcode Cloud is dropped.
- One App Store Connect API key authenticates everything Apple does in
  the run: notarizing the Mac app (it replaces the Apple ID and
  app-specific password), automatic signing of the iOS app, and the
  TestFlight upload.
- Windows stays unsigned for now. Signing must switch on by adding
  secrets, with no rewrite of the workflow.
- No auto-updater.
- The version comes from the repository (`package.json`, Cargo,
  `tauri.conf.json`, which a test keeps equal).

**Decided by the implementer, for review** (details in `docs/RELEASING.md`):
- **The workflows live in `release/workflows/`**, because sessions cannot
  push `.github/workflows/`. The owner copies them in through a PR. `scripts/check-release.sh` reports any
  difference, and `src/test/release-workflows.test.ts` parses both copies
  and checks job names, action pins, the absence of
  `pull_request_target`, and the secret names against a fixed list.
  Owner set-up is two lists in `docs/RELEASING.md`, each also handed to
  the owner as a throwaway terminal wizard; the wizards are not kept in
  the repository (owner, 14 Dec 2026).
- **One draft per version, pinned to the commit built.** The `prepare`
  job refuses a tag that is not `v<version>` or that points elsewhere,
  and refuses a version already published. It reuses the newest draft
  for the tag, clearing its assets and setting `target_commitish` to the
  commit, or else creates one. Publishing creates the tag at that commit.
  This fixes the old workflow's duplicate drafts and tags taken from
  `main`'s head.
- **iOS does not hold back the desktop release.** `publish` needs only the
  three desktop builds; `ios` is reported separately (run summary). The
  `.ipa` is a workflow artifact, not a release asset.
- **iOS build number** = `<run number>.<run attempt>` through
  `bundle.iOS.bundleVersion`, not `--build-number`, which would append a
  fourth part to `X.Y.Z`. Xcode's export is told not to renumber
  (`manageAppVersionAndBuildNumber` false, set on the runner only).
- **Windows signing mechanism:** Azure Artifact Signing (formerly Trusted
  Signing) through Tauri's `signCommand` and `artifact-signing-cli`
  0.12.0, switched on when three secrets and three variables exist. A
  `.pfx` route was not chosen: Tauri's guide applies it only to OV
  certificates issued before June 2023.
- **Secret names:** `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`,
  `APPLE_API_PRIVATE_KEY` (the `.p8` text, written to a 0600 file on the
  runner and removed after). The certificate secrets keep their names.
  `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID` become unused, and the
  owner removes them after a green run.
- **Pinned:** `tauri-action` stays at v0.6.2 (the version that ran
  before; v1.0.0 renames inputs). The Tauri crates are pinned to the npm
  minors (`~2.8`, dialog `~2.4`, opener `~2.5`), and a test compares the
  two lockfiles, so the mismatch that broke the first v0.6.0 run fails
  `cargo test` first. Node is 22 everywhere (20 is end-of-life); the
  build and tests pass on 22.
- **CI** runs `cargo test --workspace`, `cargo fmt --all --check` and
  `cargo clippy --workspace --all-targets -- -D warnings`, with
  rust-cache pointed at `src-tauri -> ../target` and `npm ci`. Clippy is
  now in the merge gate (`pr-checks.yml` `tests`), reversing the earlier
  choice to keep it out. *Cost:* a new stable lint can block merges until
  it is fixed. *To reverse:* delete the Clippy step from
  `release/workflows/pr-checks.yml` and reinstall it.
- The Xcode Cloud scripts (`src-tauri/gen/apple/ci_scripts/`) and
  `tools/tauri-options-daemon` stay in the repository, but nothing in the
  release path uses them (`docs/ios/README.md`).

*Not verified before the first run* (the run shows each one):
the minimum App Store Connect role, `agvtool` on this project,
`altool --upload-app` under Xcode 26, automatic provisioning of the iCloud
entitlements, and the Windows signing path. `docs/RELEASING.md` lists the
sources checked.

## Function library

The 150 baseline functions are implemented (see `docs/FUNCTIONS.md`). Each
function's unit rule is in its catalogue entry. The choices below are where
Unicel departs from Excel on purpose, or where a judgement was made.

### D20. Unit rules shared by the function families

**Decided.**
- Functions that keep the nature of their argument keep its unit (`ROUND`,
  `INT`, `ABS`, `LARGE`, `PERCENTILE`, `MODE`).
- Functions that only mean something for pure numbers require a
  dimensionless argument and reject a unit rather than strip it: `EXP`, `LN`,
  `LOG`, trigonometry, `FACT`, `COMBIN`, `GCD`, `LCM`, `ISEVEN`, `ISODD`,
  counts, indexes, digit counts, interest rates and period counts. Use
  `MAGNITUDE(x)` to drop a unit deliberately; `UNIT(x)` returns it as text.
- Products and quotients combine units: `PRODUCT(2m, 3m)` is `6 m^2`,
  `SUMPRODUCT` multiplies units pairwise, `SUMSQ` and `VAR.P` square the
  unit, `SLOPE` is y-unit per x-unit, `SLN(cost, salvage, life)` is money
  per unit of life.
- A step or bound is converted to the value's unit (`MOD`, `MROUND`,
  `FLOOR`/`CEILING` significance, `RANDBETWEEN`, `RANK`'s value,
  `FORECAST`'s x). A different dimension there is an error, not fail-soft.
- Criteria and lookups compare after conversion: `SUMIF(A1:A9, ">5m", ...)`
  matches a cell holding `600 cm`, and `VLOOKUP(1km, ...)` finds `1000 m`. A
  cell of another dimension does not match and is not an error. A bare
  number in a criterion (`">5"`) compares against the stored number.
- Money arguments of the financial functions share the first money
  argument's unit and the result carries it; `IRR`, `RATE` and `NPER` are
  dimensionless.
- `DAYS` and `DATEDIF` return time units (`day`, `month`, `year`), so the
  result converts.
- `VALUE("5 m")`, `VALUE("$15")` and `VALUE("15%")` read the unit. `TEXT`
  formats the number only and drops the unit.

### D21. Departures from Excel in individual functions

**Decided for now; each is easy to change.**
- Counts, positions and indexes: text functions and `LARGE`/`SMALL`/
  `QUARTILE` require whole numbers; lookups, `CHOOSE`, date parts and digit
  counts truncate as Excel does.
- `ROUNDUP`/`ROUNDDOWN` take an optional digit count (Excel requires it).
  Rounding ignores binary noise in the last place, so `ROUND(2.675, 2)` is
  2.68 and `CEILING(0.7, 0.1)` is 0.7.
- `MOD` takes the divisor's sign, as in Excel; a zero divisor is `#DIV/0!`.
- Approximate lookups scan linearly rather than by binary search; results
  agree with Excel on sorted data. `XLOOKUP` binary modes behave like the
  linear ones and it does not spill a two-dimensional return range.
- `INDEX` with a row or column of 0 (Excel's whole row/column) is an error.
  `ROW()` and `COLUMN()` need a reference argument.
- `<>` criteria are the exact complement of `=`, so `"<>5m"` also selects
  blanks, text and cells of other dimensions.
- `SUMIF`/`AVERAGEIF` require the sum range to have the criteria range's
  shape (Excel anchors at the top-left cell).
- `DATEDIF(..., "MD")` is never negative (Excel's is documented as buggy).
  `WEEKDAY` also accepts return types 11 to 17. Date arguments may be ISO
  text (`"2026-03-01"`).
- `CHAR`/`CODE` use Unicode code points; they match Excel for ASCII and
  Latin-1 only. Month and weekday names in `TEXT` are English.
- `IRR`/`RATE` use Newton's method with a bracketing fallback; with several
  roots they may pick a different one than Excel.
- `RAND` is not cryptographic.

## Open questions

### O1. Incompatible additions: error or soft warning?

**Resolved by the owner: soft warning.** See D19.

### O2. Command layer holds domain rules

**Resolved.** See D22.

### O3. A boolean value type

**Resolved.** See D50.

### O4. A date value type

**Resolved.** See D51.

### O5. Two date epochs before 1 March 1900

**Resolved.** See D26.

### O6. Error kind is lost between cells

**Resolved.** See D27.

### O7. Text shown for numbers

**Resolved.** See D28.

### O8. Loose ends in the unit layer

**Resolved** (D29, D48).

### O9. Found by the property checks

**Resolved**: tokens are their own dimension (D29), structural edits
recalculate the sheet, deleted references are real errors (D30), and
large ranges are read sparsely (D46).

### O10. Housekeeping

**Open.**
- `main` has no branch protection, so GitHub cannot auto-merge when
  checks pass; merges are done by hand after the checks are green.
- `main` carries one empty duplicate commit (`e804c01`) from a merge
  request that was retried after an ambiguous response.
- The Excel export is verified by recalculation in LibreOffice (D39) and
  Gnumeric (D44) on every test run, and was verified in Microsoft Excel by
  the owner with the self-checking workbooks (D52, D54, D55). Excel is not
  available to the automated checks, so after a change to the export the
  Excel check is repeated by hand: `cargo run --example excel_check`.
- CI's lint step (`.github/workflows/ci.yml`) runs `cargo clippy` without
  `--all-targets`, so tests and examples are not linted there. They are
  clean today (checked locally on the toolchain CI uses). The fix is in
  `release/workflows/ci.yml` and lands when the owner installs it (D60).
- The lockfile and the user guide's copyright line were settled by the
  owner (D56).

### O11. From the second architecture review, not yet done

**Resolved** (D36 to D38, D43, D45, D47 to D49, D57).
