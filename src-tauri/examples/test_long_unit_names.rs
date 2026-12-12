// Manual test example for long unit name recognition
//
// This demonstrates that long-form unit names like "miles", "feet", "hours"
// are correctly recognized and converted in Metric/Imperial display modes.

use unicel_lib::commands::workbook::{
    create_workbook_impl, get_sheet_cells_impl, get_unit_preferences_impl, set_cell_impl,
    set_display_mode_impl, update_unit_preferences_impl, AppState,
};

fn main() {
    println!("=== Long Unit Name Recognition Test ===\n");

    // Create a new workbook
    let state = AppState::default();
    create_workbook_impl(&state, "Test Workbook".to_string()).unwrap();

    // Add some cells with long-form unit names
    println!("Adding cells with long-form units:");
    println!("  A1: 60 miles");
    println!("  A2: 100 feet");
    println!("  A3: 2 hours");
    println!("  A4: 100 pounds\n");

    set_cell_impl(&state, None, "A1".to_string(), "60 miles".to_string()).unwrap();
    set_cell_impl(&state, None, "A2".to_string(), "100 feet".to_string()).unwrap();
    set_cell_impl(&state, None, "A3".to_string(), "2 hours".to_string()).unwrap();
    set_cell_impl(&state, None, "A4".to_string(), "100 pounds".to_string()).unwrap();

    // Display in AsEntered mode (no conversion)
    println!("Display Mode: AsEntered (no conversion)");
    set_display_mode_impl(&state, "AsEntered".to_string()).unwrap();
    print_cells(&state);

    // Display in Metric mode (should convert)
    println!("Display Mode: Metric (should convert to metric units)");
    set_display_mode_impl(&state, "Metric".to_string()).unwrap();

    let mut prefs = get_unit_preferences_impl(&state).unwrap();
    prefs.metric_length = "km".to_string();
    prefs.metric_mass = "kg".to_string();
    prefs.metric_time = "min".to_string();
    update_unit_preferences_impl(&state, prefs).unwrap();

    print_cells(&state);

    // Display in Imperial mode (should keep imperial units or convert)
    println!("Display Mode: Imperial (keep or convert within imperial system)");
    set_display_mode_impl(&state, "Imperial".to_string()).unwrap();
    print_cells(&state);

    println!("\n=== Test Complete ===");
}

fn print_cells(state: &AppState) {
    let cells = get_sheet_cells_impl(state, None).unwrap();
    for (addr, cell_data) in cells {
        let value_str = match &cell_data.value {
            unicel_lib::commands::workbook::CellValueData::Number { value } => {
                format!("{:.2}", value)
            }
            unicel_lib::commands::workbook::CellValueData::Text { text } => text.clone(),
            unicel_lib::commands::workbook::CellValueData::Empty => "".to_string(),
            unicel_lib::commands::workbook::CellValueData::Error { message } => {
                format!("ERROR: {}", message)
            }
            unicel_lib::commands::workbook::CellValueData::Boolean { value } => {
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
