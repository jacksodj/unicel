//! Formulas follow the workbook's currency rates (owner decision, December
//! 2026, settling D37): every conversion a formula makes between currencies
//! uses the rates saved in the workbook's unit preferences, exactly as
//! display does, and a currency without a rate there uses the unit
//! library's fixed rate. Changing a rate recalculates every formula on
//! every sheet as one undoable step; loading a file recalculates at its
//! saved rates. A sheet evaluated without a workbook keeps the library's
//! rates.

use std::path::PathBuf;
use unicel_lib::commands::workbook::{
    add_sheet_impl, create_workbook_impl, get_sheet_cells_impl, get_unit_preferences_impl,
    load_workbook_impl, redo_impl, save_workbook_impl, set_cell_impl, set_currency_rate_impl,
    undo_impl, update_unit_preferences_impl, AppState, CellData, CellValueData,
};
use unicel_lib::core::cell::{Cell, CellValue};
use unicel_lib::core::table::{CellAddr, Sheet};
use unicel_lib::core::units::UnitLibrary;
use unicel_lib::core::workbook::Workbook;

/// The library's fixed rate: 1 EUR is 1.08 USD, 1 GBP is 1.27 USD.
const LIBRARY_USD_PER_EUR: f64 = 1.08;
const LIBRARY_USD_PER_GBP: f64 = 1.27;

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0)
}

fn with_workbook() -> AppState {
    let state = AppState::default();
    create_workbook_impl(&state, "rates".into()).unwrap();
    state
}

fn set(state: &AppState, sheet: Option<usize>, address: &str, input: &str) {
    set_cell_impl(state, sheet, address.into(), input.into())
        .unwrap_or_else(|e| panic!("{address} = {input}: {e:?}"));
}

fn data(state: &AppState, sheet: Option<usize>, address: &str) -> CellData {
    get_sheet_cells_impl(state, sheet)
        .unwrap()
        .into_iter()
        .find(|(a, _)| a == address)
        .map(|(_, data)| data)
        .unwrap_or_else(|| panic!("no cell {address}"))
}

/// The stored number and unit of a cell (the workbook is As Entered).
fn value(state: &AppState, sheet: Option<usize>, address: &str) -> (f64, String) {
    let data = data(state, sheet, address);
    match data.value {
        CellValueData::Number { value } => (value, data.storage_unit),
        ref other => panic!("{address} is not a number: {other:?} ({data:?})"),
    }
}

fn boolean(state: &AppState, address: &str) -> bool {
    match data(state, None, address).value {
        CellValueData::Boolean { value } => value,
        other => panic!("{address} is not a boolean: {other:?}"),
    }
}

fn assert_value(state: &AppState, sheet: Option<usize>, address: &str, expected: f64, unit: &str) {
    let (actual, actual_unit) = value(state, sheet, address);
    assert!(
        close(actual, expected) && actual_unit == unit,
        "{address}: {actual} {actual_unit}, expected {expected} {unit}"
    );
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "unicel_currency_rates_{}_{}",
        tag,
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A workbook with 100 USD in A1 and 60 EUR in B1, and one formula for
/// every arithmetic path that converts between currencies.
fn every_path(state: &AppState) {
    set(state, None, "A1", "100 USD");
    set(state, None, "B1", "60 EUR");
    let formulas = [
        ("C1", "=A1 + B1"),           // additive alignment
        ("C2", "=B1 - A1"),           // ... into the left operand's unit
        ("C3", "=$100 + 50EUR"),      // unit literals
        ("C4", "=A1 > B1"),           // comparison
        ("C5", "=SUM(A1:B1)"),        // aggregates over mixed currencies
        ("C6", "=AVERAGE(A1:B1)"),    //
        ("C7", "=MIN(A1:B1)"),        //
        ("C8", "=MAX(A1:B1)"),        //
        ("C9", "=CONVERT(A1, 1EUR)"), // CONVERT
        ("C10", "=A1 / B1"),          // cancellation in `/`
        ("C11", "=A1 * 2 / 1EUR"),    // ... and after `*`
        ("C12", "=A1 = B1"),          // equality at the rate
    ];
    for (address, formula) in formulas {
        set(state, None, address, formula);
    }
}

/// What [`every_path`] computes when one US dollar buys `eur_per_usd` euros.
fn assert_every_path(state: &AppState, eur_per_usd: f64) {
    let b1_in_usd = 60.0 / eur_per_usd;
    assert_value(state, None, "C1", 100.0 + b1_in_usd, "USD");
    assert_value(state, None, "C2", 60.0 - 100.0 * eur_per_usd, "EUR");
    assert_value(state, None, "C3", 100.0 + 50.0 / eur_per_usd, "$");
    assert_eq!(boolean(state, "C4"), 100.0 > b1_in_usd, "C4");
    assert_value(state, None, "C5", 100.0 + b1_in_usd, "USD");
    assert_value(state, None, "C6", (100.0 + b1_in_usd) / 2.0, "USD");
    assert_value(state, None, "C7", b1_in_usd.min(100.0), "USD");
    assert_value(state, None, "C8", b1_in_usd.max(100.0), "USD");
    assert_value(state, None, "C9", 100.0 * eur_per_usd, "EUR");
    assert_value(state, None, "C10", 100.0 / b1_in_usd, "");
    assert_value(state, None, "C11", 200.0 * eur_per_usd, "");
    assert_eq!(boolean(state, "C12"), close(b1_in_usd, 100.0), "C12");
}

#[test]
fn every_arithmetic_path_uses_the_workbooks_rate() {
    let state = with_workbook();
    every_path(&state);
    // Out of the box the workbook's EUR rate is the library's.
    assert_every_path(&state, 1.0 / LIBRARY_USD_PER_EUR);

    // At 0.6 EUR per USD, 60 EUR is exactly 100 USD.
    set_currency_rate_impl(&state, "EUR".into(), 0.6).unwrap();
    assert_every_path(&state, 0.6);
    assert!(boolean(&state, "C12"), "60 EUR equals 100 USD at 0.6");

    set_currency_rate_impl(&state, "EUR".into(), 0.5).unwrap();
    assert_every_path(&state, 0.5);
}

#[test]
fn a_formula_entered_after_a_rate_change_uses_the_new_rate() {
    let state = with_workbook();
    set_currency_rate_impl(&state, "EUR".into(), 0.5).unwrap();
    every_path(&state);
    assert_every_path(&state, 0.5);
}

#[test]
fn a_currency_without_a_workbook_rate_uses_the_librarys() {
    let state = with_workbook();
    let mut preferences = get_unit_preferences_impl(&state).unwrap();
    preferences.currency_rates.remove("GBP");
    preferences.currency_rates.insert("EUR".into(), 0.5);
    update_unit_preferences_impl(&state, preferences).unwrap();

    set(&state, None, "A1", "=$100 + 10GBP");
    assert_value(&state, None, "A1", 100.0 + 10.0 * LIBRARY_USD_PER_GBP, "$");
    // GBP at the library's rate, EUR at the workbook's: 10 EUR is 20 USD.
    set(&state, None, "A2", "=10GBP + 10EUR");
    assert_value(&state, None, "A2", 10.0 + 20.0 / LIBRARY_USD_PER_GBP, "GBP");
    set(&state, None, "A3", "=CONVERT(10GBP, 1EUR)");
    assert_value(&state, None, "A3", 10.0 * LIBRARY_USD_PER_GBP * 0.5, "EUR");
    // Units that are not currencies are untouched.
    set(&state, None, "A4", "=1m + 50cm");
    assert_value(&state, None, "A4", 1.5, "m");
}

#[test]
fn a_rate_change_recalculates_dependents_on_every_sheet() {
    let state = with_workbook();
    set(&state, Some(0), "A1", "10 EUR");
    let second = add_sheet_impl(&state).unwrap();
    let third = add_sheet_impl(&state).unwrap();
    set(&state, Some(second), "A1", "=$0 + Sheet1!A1");
    set(&state, Some(third), "A1", "=Sheet2!A1 * 2");
    set(&state, Some(third), "A2", "=SUM(Sheet1!A1:A1, Sheet2!A1)");
    assert_value(&state, Some(second), "A1", 10.0 * LIBRARY_USD_PER_EUR, "$");

    set_currency_rate_impl(&state, "EUR".into(), 0.5).unwrap();
    assert_value(&state, Some(second), "A1", 20.0, "$");
    assert_value(&state, Some(third), "A1", 40.0, "$");
    // EUR first: 10 EUR + 20 USD (10 EUR) = 20 EUR.
    assert_value(&state, Some(third), "A2", 20.0, "EUR");

    // Replacing the preferences whole does the same.
    let mut preferences = get_unit_preferences_impl(&state).unwrap();
    preferences.currency_rates.insert("EUR".into(), 0.25);
    update_unit_preferences_impl(&state, preferences).unwrap();
    assert_value(&state, Some(second), "A1", 40.0, "$");
    assert_value(&state, Some(third), "A1", 80.0, "$");
}

#[test]
fn undo_and_redo_restore_the_rate_and_the_values() {
    let state = with_workbook();
    set(&state, None, "A1", "10 EUR");
    set(&state, None, "B1", "=$0 + A1");
    let second = add_sheet_impl(&state).unwrap();
    set(&state, Some(second), "A1", "=Sheet1!B1 * 3");
    let library_b1 = 10.0 * LIBRARY_USD_PER_EUR;

    set_currency_rate_impl(&state, "EUR".into(), 0.5).unwrap();
    assert_value(&state, Some(0), "B1", 20.0, "$");
    assert_value(&state, Some(second), "A1", 60.0, "$");

    // One step undoes the rate and every value computed from it.
    undo_impl(&state).unwrap();
    let rate = get_unit_preferences_impl(&state)
        .unwrap()
        .currency_rate("EUR")
        .unwrap();
    assert!(close(rate, 1.0 / LIBRARY_USD_PER_EUR), "EUR rate {rate}");
    assert_value(&state, Some(0), "B1", library_b1, "$");
    assert_value(&state, Some(second), "A1", 3.0 * library_b1, "$");

    redo_impl(&state).unwrap();
    assert_eq!(
        get_unit_preferences_impl(&state)
            .unwrap()
            .currency_rate("EUR"),
        Some(0.5)
    );
    assert_value(&state, Some(0), "B1", 20.0, "$");
    assert_value(&state, Some(second), "A1", 60.0, "$");

    // The same for replacing the preferences.
    let mut preferences = get_unit_preferences_impl(&state).unwrap();
    preferences.currency_rates.insert("EUR".into(), 0.25);
    update_unit_preferences_impl(&state, preferences).unwrap();
    assert_value(&state, Some(second), "A1", 120.0, "$");
    undo_impl(&state).unwrap();
    assert_value(&state, Some(0), "B1", 20.0, "$");
    assert_value(&state, Some(second), "A1", 60.0, "$");
}

#[test]
fn a_saved_file_loads_and_recalculates_at_its_own_rates() {
    let dir = temp_dir("roundtrip");
    let path = dir.join("rates.usheet");
    let state = with_workbook();
    set(&state, None, "A1", "10 EUR");
    set(&state, None, "B1", "=$0 + A1");
    set_currency_rate_impl(&state, "EUR".into(), 0.5).unwrap();
    save_workbook_impl(&state, path.to_string_lossy().into_owned()).unwrap();

    let reopened = AppState::default();
    load_workbook_impl(&reopened, path.to_string_lossy().into_owned()).unwrap();
    assert_eq!(
        get_unit_preferences_impl(&reopened)
            .unwrap()
            .currency_rate("EUR"),
        Some(0.5)
    );
    assert_value(&reopened, None, "B1", 20.0, "$");

    // The value comes from recalculating at the file's rate, not from the
    // value stored in the file: change only the rate in the file.
    let text = std::fs::read_to_string(&path).unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["workbook"]["settings"]["unit_preferences"]["currency_rates"]["EUR"] =
        serde_json::json!(0.25);
    std::fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
    let edited = AppState::default();
    load_workbook_impl(&edited, path.to_string_lossy().into_owned()).unwrap();
    assert_value(&edited, None, "B1", 40.0, "$");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_sheet_without_a_workbook_uses_the_librarys_rates() {
    let mut sheet = Sheet::new();
    sheet
        .set(CellAddr::new("A", 1), Cell::new(10.0, eur()))
        .unwrap();
    sheet
        .set(CellAddr::new("B", 1), Cell::with_formula("=$0 + A1"))
        .unwrap();
    let (value, unit) = sheet.evaluate_formula("=$0 + A1").unwrap();
    assert!(
        matches!(value, CellValue::Number(n) if close(n, 10.0 * LIBRARY_USD_PER_EUR)),
        "{value:?}"
    );
    assert_eq!(unit.to_string(), "$");
    let (value, _) = sheet.evaluate_formula("=CONVERT(1USD, 1EUR)").unwrap();
    assert!(
        matches!(value, CellValue::Number(n) if close(n, 1.0 / LIBRARY_USD_PER_EUR)),
        "{value:?}"
    );

    // The same sheet inside a workbook with its own rate follows the rate;
    // evaluated on its own it still does not.
    let mut workbook = Workbook::new("rates");
    workbook.set_currency_rate("EUR", 0.5).unwrap();
    workbook
        .set_cell(0, CellAddr::new("A", 1), Cell::new(10.0, eur()))
        .unwrap();
    workbook
        .set_cell(0, CellAddr::new("B", 1), Cell::with_formula("=$0 + A1"))
        .unwrap();
    let b1 = workbook
        .get_sheet(0)
        .unwrap()
        .get(&CellAddr::new("B", 1))
        .unwrap()
        .as_number()
        .unwrap();
    assert!(close(b1, 20.0), "{b1}");
    let (alone, _) = workbook
        .get_sheet(0)
        .unwrap()
        .evaluate_formula("=$0 + A1")
        .unwrap();
    assert!(
        matches!(alone, CellValue::Number(n) if close(n, 10.0 * LIBRARY_USD_PER_EUR)),
        "{alone:?}"
    );
}

fn eur() -> unicel_lib::core::units::Unit {
    unicel_lib::core::units::parse_unit("EUR", &UnitLibrary::new()).unwrap()
}

/// The MCP conversion tools answer for the workbook the server holds, at
/// its rates, with the library's rate for a currency it has none for.
#[test]
fn mcp_conversion_tools_use_the_workbooks_rates() {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use unicel_lib::mcp::{ToolContent, ToolHandler};

    let mut workbook = Workbook::new("rates");
    let mut preferences = workbook.unit_preferences().clone();
    preferences.currency_rates.insert("EUR".into(), 0.5);
    preferences.currency_rates.remove("GBP");
    workbook.set_unit_preferences(preferences).unwrap();
    let handler = ToolHandler::new(Arc::new(Mutex::new(workbook)), Arc::new(UnitLibrary::new()));
    let call = |tool: &str, args: serde_json::Value| {
        let args: HashMap<String, serde_json::Value> = serde_json::from_value(args).unwrap();
        let result = handler.handle_tool_call(tool, Some(args));
        assert_eq!(result.is_error, Some(false), "{tool}: {result:?}");
        let ToolContent::Text { text } = &result.content[0] else {
            panic!("{tool}: no text");
        };
        serde_json::from_str::<serde_json::Value>(text).unwrap()
    };

    let converted = call(
        "convert_value",
        serde_json::json!({"value": 10.0, "from_unit": "USD", "to_unit": "EUR"}),
    );
    assert!(close(
        converted["converted"]["value"].as_f64().unwrap(),
        5.0
    ));
    let rate = call(
        "get_conversion_rate",
        serde_json::json!({"from_unit": "EUR/hr", "to_unit": "USD/hr"}),
    );
    assert!(close(rate["rate"].as_f64().unwrap(), 2.0), "{rate}");
    let fallback = call(
        "get_conversion_rate",
        serde_json::json!({"from_unit": "GBP", "to_unit": "EUR"}),
    );
    assert!(
        close(
            fallback["rate"].as_f64().unwrap(),
            LIBRARY_USD_PER_GBP * 0.5
        ),
        "{fallback}"
    );
}
