// Manual test example for long unit name recognition
//
// This demonstrates that long-form unit names like "miles", "feet", "hours"
// are correctly recognized and converted in Metric/Imperial display modes.

use unicel_app::AppState;

fn main() {
    println!("=== Long Unit Name Recognition Test ===\n");

    // Create a new workbook
    let state = AppState::default();
    state.create_workbook("Test Workbook".to_string()).unwrap();

    // Add some cells with long-form unit names
    println!("Adding cells with long-form units:");
    println!("  A1: 60 miles");
    println!("  A2: 100 feet");
    println!("  A3: 2 hours");
    println!("  A4: 100 pounds\n");

    state
        .set_cell(None, "A1".to_string(), "60 miles".to_string(), None)
        .unwrap();
    state
        .set_cell(None, "A2".to_string(), "100 feet".to_string(), None)
        .unwrap();
    state
        .set_cell(None, "A3".to_string(), "2 hours".to_string(), None)
        .unwrap();
    state
        .set_cell(None, "A4".to_string(), "100 pounds".to_string(), None)
        .unwrap();

    // Display in AsEntered mode (no conversion)
    println!("Display Mode: AsEntered (no conversion)");
    state.set_display_mode("AsEntered".to_string()).unwrap();
    print_cells(&state);

    // Display in Metric mode (should convert)
    println!("Display Mode: Metric (should convert to metric units)");
    state.set_display_mode("Metric".to_string()).unwrap();

    let mut prefs = state.get_unit_preferences().unwrap();
    prefs.metric_length = "km".to_string();
    prefs.metric_mass = "kg".to_string();
    prefs.metric_time = "min".to_string();
    state.update_unit_preferences(prefs).unwrap();

    print_cells(&state);

    // Display in Imperial mode (should keep imperial units or convert)
    println!("Display Mode: Imperial (keep or convert within imperial system)");
    state.set_display_mode("Imperial".to_string()).unwrap();
    print_cells(&state);

    println!("\n=== Test Complete ===");
}

fn print_cells(state: &AppState) {
    let cells = state.get_sheet_cells(None).unwrap();
    for (addr, cell_data) in cells {
        let value_str = match &cell_data.value {
            unicel_app::CellValueData::Number { value } => {
                format!("{:.2}", value)
            }
            unicel_app::CellValueData::Text { text } => text.clone(),
            unicel_app::CellValueData::Empty => "".to_string(),
            unicel_app::CellValueData::Error { message } => {
                format!("ERROR: {}", message)
            }
            unicel_app::CellValueData::Boolean { value } => {
                if *value { "TRUE" } else { "FALSE" }.to_string()
            }
        };

        let display_unit = cell_data
            .display_unit
            .as_ref()
            .unwrap_or(&cell_data.storage_unit);

        println!(
            "  {}: {} {} (stored as: {})",
            addr, value_str, display_unit, cell_data.storage_unit
        );
    }
    println!();
}
