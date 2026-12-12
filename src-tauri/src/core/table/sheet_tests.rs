use super::*;
use crate::core::units::{BaseDimension, Unit};

#[test]
fn test_cell_addr() {
    let addr = CellAddr::new("A", 1);
    assert_eq!(addr.to_string(), "A1");

    let addr = CellAddr::from_string("B12").unwrap();
    assert_eq!(addr.col, "B");
    assert_eq!(addr.row, 12);
}

#[test]
fn test_dependency_graph() {
    let mut graph = DependencyGraph::new();

    let a1 = CellAddr::new("A", 1);
    let a2 = CellAddr::new("A", 2);
    let a3 = CellAddr::new("A", 3);

    // A3 = A1 + A2
    graph.add_dependency(a3.clone(), a1.clone());
    graph.add_dependency(a3.clone(), a2.clone());

    let deps = graph.get_dependencies(&a3);
    assert_eq!(deps.len(), 2);
    assert!(deps.contains(&a1));
    assert!(deps.contains(&a2));

    let dependents = graph.get_dependents(&a1);
    assert_eq!(dependents.len(), 1);
    assert!(dependents.contains(&a3));
}

#[test]
fn test_circular_reference_detection() {
    let mut graph = DependencyGraph::new();

    let a1 = CellAddr::new("A", 1);
    let a2 = CellAddr::new("A", 2);
    let a3 = CellAddr::new("A", 3);

    // A2 = A1 + 1
    graph.add_dependency(a2.clone(), a1.clone());
    // A3 = A2 + 1
    graph.add_dependency(a3.clone(), a2.clone());

    // No circular reference yet
    assert!(!graph.has_circular_reference(&a1));
    assert!(!graph.has_circular_reference(&a2));
    assert!(!graph.has_circular_reference(&a3));

    // Now create circular reference: A1 = A3 + 1
    graph.add_dependency(a1.clone(), a3.clone());

    // Should detect circular reference
    assert!(graph.has_circular_reference(&a1));
    assert!(graph.has_circular_reference(&a2));
    assert!(graph.has_circular_reference(&a3));
}

#[test]
fn test_sheet_set_get() {
    let mut sheet = Sheet::new();
    let addr = CellAddr::new("A", 1);
    let cell = Cell::new(42.0, Unit::dimensionless());

    sheet.set(addr.clone(), cell).unwrap();

    let retrieved = sheet.get(&addr).unwrap();
    assert_eq!(retrieved.as_number(), Some(42.0));
}

#[test]
fn test_formula_evaluation() {
    let mut sheet = Sheet::new();

    // Set A1 = 100m
    let a1 = CellAddr::new("A", 1);
    sheet
        .set(
            a1,
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Set A2 = 50m
    let a2 = CellAddr::new("A", 2);
    sheet
        .set(
            a2,
            Cell::new(50.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate A1 + A2
    let (value, unit) = sheet.evaluate_formula("=A1 + A2").unwrap();
    assert_eq!(value, CellValue::Number(150.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_extract_cell_refs() {
    let expr = Expr::new_add(Expr::cell_ref("A", 1), Expr::cell_ref("B", 2));

    let refs = extract_cell_refs(&expr, "Sheet1", None);
    assert_eq!(refs.cells.len(), 2);
    assert!(refs.cells.contains(&CellAddr::new("A", 1)));
    assert!(refs.cells.contains(&CellAddr::new("B", 2)));
    assert!(refs.ranges.is_empty());
}

#[test]
fn a_range_is_extracted_as_one_rectangle() {
    let expr = parse_formula("=SUM(A1:ZZZ9999) + A5 + B1 + SUM(A1:ZZZ9999) + AAAA1").unwrap();
    let refs = extract_cell_refs(&expr, "Sheet1", None);
    let range = CellRange::new(&CellAddr::new("A", 1), &CellAddr::new("ZZZ", 9999)).unwrap();
    assert_eq!(refs.ranges, vec![range]);
    // Corners and cells inside the rectangle are covered by it.
    assert_eq!(
        refs.cells,
        std::collections::HashSet::from([CellAddr::new("AAAA", 1)])
    );
}

#[test]
fn test_sum_function() {
    let mut sheet = Sheet::new();

    // Set up cells A1-A3
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(20.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(30.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate SUM(A1:A3)
    let (value, unit) = sheet.evaluate_formula("=SUM(A1:A3)").unwrap();
    assert_eq!(value, CellValue::Number(60.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_sum_with_individual_args() {
    let mut sheet = Sheet::new();

    // Set up cells
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(20.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate SUM(A1, A2)
    let (value, unit) = sheet.evaluate_formula("=SUM(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(30.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_average_function() {
    let mut sheet = Sheet::new();

    // Set up cells A1-A4
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(20.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(30.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 4),
            Cell::new(40.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate AVERAGE(A1:A4)
    let (value, unit) = sheet.evaluate_formula("=AVERAGE(A1:A4)").unwrap();
    assert_eq!(value, CellValue::Number(25.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_sum_with_unit_conversion() {
    let mut sheet = Sheet::new();

    // Set up cells with different but compatible units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(50.0, Unit::simple("cm", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate SUM(A1, A2) - should convert cm to m
    let (value, unit) = sheet.evaluate_formula("=SUM(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(100.5)); // 100m + 0.5m
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_convert_function() {
    let mut sheet = Sheet::new();

    // Set up a cell with meters
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(1000.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Convert meters to kilometers: CONVERT(A1, 1km)
    let (value, unit) = sheet.evaluate_formula("=CONVERT(A1, 1km)").unwrap();
    assert_eq!(value, CellValue::Number(1.0)); // 1000m = 1km
    assert_eq!(unit.canonical(), "km");

    // Convert meters to feet
    let (value, unit) = sheet.evaluate_formula("=CONVERT(A1, 1ft)").unwrap();
    if let CellValue::Number(num) = value {
        assert!((num - 3280.84).abs() < 0.1); // 1000m ≈ 3280.84ft
    } else {
        panic!("Expected numeric value");
    }
    assert_eq!(unit.canonical(), "ft");
}

#[test]
fn test_convert_with_cell_reference() {
    let mut sheet = Sheet::new();

    // Set up cells
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("B", 1),
            Cell::new(1.0, Unit::simple("km", BaseDimension::Length)),
        )
        .unwrap();

    // Convert A1 to the unit of B1
    let (value, unit) = sheet.evaluate_formula("=CONVERT(A1, B1)").unwrap();
    assert_eq!(value, CellValue::Number(0.1)); // 100m = 0.1km
    assert_eq!(unit.canonical(), "km");
}

#[test]
fn test_count_function() {
    let mut sheet = Sheet::new();

    // Set up cells A1-A5 (only 3 have values)
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(20.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 4),
            Cell::new(40.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    // A3 and A5 are empty

    // Evaluate COUNT(A1:A5)
    let (value, unit) = sheet.evaluate_formula("=COUNT(A1:A5)").unwrap();
    assert_eq!(value, CellValue::Number(3.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_count_with_individual_args() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::dimensionless()),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(20.0, Unit::dimensionless()),
        )
        .unwrap();

    // Evaluate COUNT(A1, A2, 5)
    let (value, unit) = sheet.evaluate_formula("=COUNT(A1, A2, 5)").unwrap();
    assert_eq!(value, CellValue::Number(3.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_min_function() {
    let mut sheet = Sheet::new();

    // Set up cells A1-A4
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(30.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(40.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 4),
            Cell::new(20.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate MIN(A1:A4)
    let (value, unit) = sheet.evaluate_formula("=MIN(A1:A4)").unwrap();
    assert_eq!(value, CellValue::Number(10.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_min_with_unit_conversion() {
    let mut sheet = Sheet::new();

    // Set up cells with different but compatible units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(50.0, Unit::simple("cm", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate MIN(A1, A2) - should convert cm to m and compare
    let (value, unit) = sheet.evaluate_formula("=MIN(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(0.5)); // 50cm = 0.5m, which is the minimum
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_max_function() {
    let mut sheet = Sheet::new();

    // Set up cells A1-A4
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(30.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(40.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 4),
            Cell::new(20.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate MAX(A1:A4)
    let (value, unit) = sheet.evaluate_formula("=MAX(A1:A4)").unwrap();
    assert_eq!(value, CellValue::Number(40.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_max_with_unit_conversion() {
    let mut sheet = Sheet::new();

    // Set up cells with different but compatible units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(1.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(150.0, Unit::simple("cm", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate MAX(A1, A2) - should convert cm to m and compare
    let (value, unit) = sheet.evaluate_formula("=MAX(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(1.5)); // 150cm = 1.5m, which is the maximum
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_abs_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(-42.5, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate ABS(A1)
    let (value, unit) = sheet.evaluate_formula("=ABS(A1)").unwrap();
    assert_eq!(value, CellValue::Number(42.5));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_abs_with_positive_value() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(42.5, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate ABS(A1)
    let (value, unit) = sheet.evaluate_formula("=ABS(A1)").unwrap();
    assert_eq!(value, CellValue::Number(42.5));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_round_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(42.567, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate ROUND(A1)
    let (value, unit) = sheet.evaluate_formula("=ROUND(A1)").unwrap();
    assert_eq!(value, CellValue::Number(43.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_round_with_decimals() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(42.567, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate ROUND(A1, 2)
    let (value, unit) = sheet.evaluate_formula("=ROUND(A1, 2)").unwrap();
    assert_eq!(value, CellValue::Number(42.57));
    assert_eq!(unit.canonical(), "m");

    // Evaluate ROUND(A1, 1)
    let (value, unit) = sheet.evaluate_formula("=ROUND(A1, 1)").unwrap();
    assert_eq!(value, CellValue::Number(42.6));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_floor_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(42.9, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate FLOOR(A1)
    let (value, unit) = sheet.evaluate_formula("=FLOOR(A1)").unwrap();
    assert_eq!(value, CellValue::Number(42.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_ceil_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(42.1, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate CEIL(A1)
    let (value, unit) = sheet.evaluate_formula("=CEIL(A1)").unwrap();
    assert_eq!(value, CellValue::Number(43.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_trunc_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(42.9, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate TRUNC(A1)
    let (value, unit) = sheet.evaluate_formula("=TRUNC(A1)").unwrap();
    assert_eq!(value, CellValue::Number(42.0));
    assert_eq!(unit.canonical(), "m");

    // Test negative value
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(-42.9, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    let (value, unit) = sheet.evaluate_formula("=TRUNC(A2)").unwrap();
    assert_eq!(value, CellValue::Number(-42.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_mod_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(17.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate MOD(A1, A2)
    let (value, unit) = sheet.evaluate_formula("=MOD(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(2.0)); // 17 % 5 = 2
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_mod_with_unit_conversion() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(30.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // Evaluate MOD(A1, A2)
    let (value, unit) = sheet.evaluate_formula("=MOD(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(10.0)); // 100 % 30 = 10
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_sign_function() {
    let mut sheet = Sheet::new();

    // Positive value
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(42.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    let (value, unit) = sheet.evaluate_formula("=SIGN(A1)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));
    assert!(unit.is_dimensionless());

    // Negative value
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(-42.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    let (value, unit) = sheet.evaluate_formula("=SIGN(A2)").unwrap();
    assert_eq!(value, CellValue::Number(-1.0));
    assert!(unit.is_dimensionless());

    // Zero
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(0.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    let (value, unit) = sheet.evaluate_formula("=SIGN(A3)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_min_incompatible_units() {
    let mut sheet = Sheet::new();

    // Set up cells with incompatible units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(50.0, Unit::simple("kg", BaseDimension::Mass)),
        )
        .unwrap();

    // Incompatible units fail soft: raw numbers, dimensionless, with a warning.
    let result = sheet.evaluate_formula_result("=MIN(A1, A2)", None).unwrap();
    assert_eq!(result.as_number(), Some(50.0));
    assert!(result.unit.is_dimensionless());
    assert!(result.warning.is_some());
}

#[test]
fn test_max_incompatible_units() {
    let mut sheet = Sheet::new();

    // Set up cells with incompatible units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(50.0, Unit::simple("kg", BaseDimension::Mass)),
        )
        .unwrap();

    // Incompatible units fail soft: raw numbers, dimensionless, with a warning.
    let result = sheet.evaluate_formula_result("=MAX(A1, A2)", None).unwrap();
    assert_eq!(result.as_number(), Some(100.0));
    assert!(result.unit.is_dimensionless());
    assert!(result.warning.is_some());
}

#[test]
fn test_mod_incompatible_units() {
    let mut sheet = Sheet::new();

    // Set up cells with incompatible units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(50.0, Unit::simple("kg", BaseDimension::Mass)),
        )
        .unwrap();

    // Evaluate MOD(A1, A2) - should error
    let result = sheet.evaluate_formula("=MOD(A1, A2)");
    assert!(result.is_err());
}

#[test]
fn test_sqrt_dimensionless() {
    let sheet = Sheet::new();
    // SQRT(4) = 2 (dimensionless)
    let (value, unit) = sheet.evaluate_formula("=SQRT(4)").unwrap();
    assert_eq!(value, CellValue::Number(2.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_sqrt_area_to_length() {
    let mut sheet = Sheet::new();
    // Create a compound unit for area: m²
    let area_unit = Unit::compound("m²", vec![(BaseDimension::Length, 2)], vec![]);

    sheet
        .set(CellAddr::new("A", 1), Cell::new(100.0, area_unit))
        .unwrap();

    // SQRT(100 m²) = 10 m
    let (value, unit) = sheet.evaluate_formula("=SQRT(A1)").unwrap();
    assert_eq!(value, CellValue::Number(10.0));
    // Result should be length with exponent 1
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_sqrt_compound_units() {
    let mut sheet = Sheet::new();
    // Create m²/s²
    let compound_unit = Unit::compound(
        "m²/s²",
        vec![(BaseDimension::Length, 2)],
        vec![(BaseDimension::Time, 2)],
    );

    sheet
        .set(CellAddr::new("A", 1), Cell::new(100.0, compound_unit))
        .unwrap();

    // SQRT(100 m²/s²) = 10 m/s
    let (value, unit) = sheet.evaluate_formula("=SQRT(A1)").unwrap();
    assert_eq!(value, CellValue::Number(10.0));
    // Result should be m/s
    assert_eq!(unit.canonical(), "m/s");
}

#[test]
fn test_sqrt_fractional_exponent() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // SQRT(100 m) = 10 m^0.5 (fractional exponent)
    let (value, unit) = sheet.evaluate_formula("=SQRT(A1)").unwrap();
    assert_eq!(value, CellValue::Number(10.0));
    // Result should have fractional exponent (m^0.5)
    // The unit system will represent this as a compound unit
    assert!(!unit.is_dimensionless());
}

#[test]
fn test_sqrt_negative_error() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(-4.0, Unit::dimensionless()),
        )
        .unwrap();

    // SQRT(-4) should error
    let result = sheet.evaluate_formula("=SQRT(A1)");
    assert!(result.is_err());
}

#[test]
fn test_power_integer_exponent() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // POWER(5 m, 2) = 25 m²
    let (value, unit) = sheet.evaluate_formula("=POWER(A1, 2)").unwrap();
    assert_eq!(value, CellValue::Number(25.0));
    // Result should be m² (or m^2 depending on canonical form)
    assert!(unit.canonical() == "m²" || unit.canonical() == "m^2");
}

#[test]
fn test_power_cube() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(2.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // POWER(2 m, 3) = 8 m³
    let (value, unit) = sheet.evaluate_formula("=POWER(A1, 3)").unwrap();
    assert_eq!(value, CellValue::Number(8.0));
    // Result should be m³ (or m^3 depending on canonical form)
    assert!(unit.canonical() == "m³" || unit.canonical() == "m^3");
}

#[test]
fn test_power_fractional_exponent() {
    let mut sheet = Sheet::new();
    // Create m³
    let volume_unit = Unit::compound("m³", vec![(BaseDimension::Length, 3)], vec![]);

    sheet
        .set(CellAddr::new("A", 1), Cell::new(8.0, volume_unit))
        .unwrap();

    // POWER(8 m³, 1/3) = 2 m (cube root)
    // Note: 1/3 evaluates to approximately 0.333...
    let (value, unit) = sheet.evaluate_formula("=POWER(A1, 0.333333333)").unwrap();
    if let CellValue::Number(num) = value {
        assert!((num - 2.0).abs() < 0.001); // Allow small floating point error
    } else {
        panic!("Expected numeric value");
    }
    // Result should be m
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_power_negative_exponent() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(2.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // POWER(2 m, -1) = 0.5 m⁻¹
    let (value, unit) = sheet.evaluate_formula("=POWER(A1, -1)").unwrap();
    assert_eq!(value, CellValue::Number(0.5));
    // Result should have negative exponent (m⁻¹ or 1/m)
    assert!(!unit.is_dimensionless());
}

#[test]
fn test_power_zero_exponent() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // POWER(5 m, 0) = 1 (dimensionless, any unit^0 = 1)
    let (value, unit) = sheet.evaluate_formula("=POWER(A1, 0)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_power_dimensionless() {
    let sheet = Sheet::new();
    // POWER(2, 3) = 8
    let (value, unit) = sheet.evaluate_formula("=POWER(2, 3)").unwrap();
    assert_eq!(value, CellValue::Number(8.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_power_compound_units() {
    let mut sheet = Sheet::new();
    // Create kg/s
    let compound_unit = Unit::compound(
        "kg/s",
        vec![(BaseDimension::Mass, 1)],
        vec![(BaseDimension::Time, 1)],
    );

    sheet
        .set(CellAddr::new("A", 1), Cell::new(2.0, compound_unit))
        .unwrap();

    // POWER(2 kg/s, 3) = 8 kg³/s³
    let (value, unit) = sheet.evaluate_formula("=POWER(A1, 3)").unwrap();
    assert_eq!(value, CellValue::Number(8.0));
    // Result should be kg³/s³ (or kg^3/s^3 depending on canonical form)
    assert!(unit.canonical() == "kg³/s³" || unit.canonical() == "kg^3/s^3");
}

#[test]
fn test_power_exponent_must_be_dimensionless() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(2.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("B", 1),
            Cell::new(2.0, Unit::simple("s", BaseDimension::Time)),
        )
        .unwrap();

    // POWER(2 m, 2 s) should error - exponent must be dimensionless
    let result = sheet.evaluate_formula("=POWER(A1, B1)");
    assert!(result.is_err());
}

#[test]
fn test_sqrt_as_power_half() {
    let mut sheet = Sheet::new();
    // Create m²
    let area_unit = Unit::compound("m²", vec![(BaseDimension::Length, 2)], vec![]);

    sheet
        .set(CellAddr::new("A", 1), Cell::new(100.0, area_unit))
        .unwrap();

    // SQRT(100 m²) should equal POWER(100 m², 0.5)
    let (sqrt_value, sqrt_unit) = sheet.evaluate_formula("=SQRT(A1)").unwrap();
    let (power_value, power_unit) = sheet.evaluate_formula("=POWER(A1, 0.5)").unwrap();

    assert_eq!(sqrt_value, power_value);
    assert_eq!(sqrt_unit.canonical(), power_unit.canonical());
}

// ========== Comparison and Logic Function Tests ==========

#[test]
fn test_gt_function_same_units() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // 10m > 5m → TRUE (1.0)
    let (value, unit) = sheet.evaluate_formula("=GT(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));
    assert!(unit.is_dimensionless());

    // 5m > 10m → FALSE (0.0)
    let (value, unit) = sheet.evaluate_formula("=GT(A2, A1)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_lt_function_same_units() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // 5m < 10m → TRUE (1.0)
    let (value, unit) = sheet.evaluate_formula("=LT(A2, A1)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));
    assert!(unit.is_dimensionless());

    // 10m < 5m → FALSE (0.0)
    let (value, unit) = sheet.evaluate_formula("=LT(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_gte_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // 10m >= 10m → TRUE (1.0)
    let (value, _) = sheet.evaluate_formula("=GTE(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));

    // 10m >= 5m → TRUE (1.0)
    let (value, _) = sheet.evaluate_formula("=GTE(A1, A3)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));

    // 5m >= 10m → FALSE (0.0)
    let (value, _) = sheet.evaluate_formula("=GTE(A3, A1)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
}

#[test]
fn test_lte_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(15.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // 10m <= 10m → TRUE (1.0)
    let (value, _) = sheet.evaluate_formula("=LTE(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));

    // 10m <= 15m → TRUE (1.0)
    let (value, _) = sheet.evaluate_formula("=LTE(A1, A3)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));

    // 15m <= 10m → FALSE (0.0)
    let (value, _) = sheet.evaluate_formula("=LTE(A3, A1)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
}

#[test]
fn test_eq_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // 10m == 10m → TRUE (1.0)
    let (value, _) = sheet.evaluate_formula("=EQ(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));

    // 10m == 5m → FALSE (0.0)
    let (value, _) = sheet.evaluate_formula("=EQ(A1, A3)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
}

#[test]
fn test_ne_function() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // 10m != 5m → TRUE (1.0)
    let (value, _) = sheet.evaluate_formula("=NE(A1, A3)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));

    // 10m != 10m → FALSE (0.0)
    let (value, _) = sheet.evaluate_formula("=NE(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
}

#[test]
fn test_gt_with_unit_conversion() {
    let mut sheet = Sheet::new();

    // 1000m vs 1km
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(1000.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(1.0, Unit::simple("km", BaseDimension::Length)),
        )
        .unwrap();

    // 1000m > 1km → FALSE (1000m == 1km)
    let (value, _) = sheet.evaluate_formula("=GT(A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));

    // 50cm vs 1m
    sheet
        .set(
            CellAddr::new("B", 1),
            Cell::new(50.0, Unit::simple("cm", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("B", 2),
            Cell::new(1.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // 50cm < 1m → TRUE
    let (value, _) = sheet.evaluate_formula("=LT(B1, B2)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));
}

#[test]
fn test_comparison_incompatible_units() {
    let mut sheet = Sheet::new();

    // 10m vs 5s (incompatible)
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(5.0, Unit::simple("s", BaseDimension::Time)),
        )
        .unwrap();

    // GT(10m, 5s) → Error
    let result = sheet.evaluate_formula("=GT(A1, A2)");
    assert!(result.is_err());

    // LT(10m, 5s) → Error
    let result = sheet.evaluate_formula("=LT(A1, A2)");
    assert!(result.is_err());

    // EQ(10m, 5s) → Error
    let result = sheet.evaluate_formula("=EQ(A1, A2)");
    assert!(result.is_err());
}

#[test]
fn test_if_function_true_branch() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(200.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // IF(1, 100m, 200m) → 100m
    let (value, unit) = sheet.evaluate_formula("=IF(1, A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(100.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_if_function_false_branch() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(200.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // IF(0, 100m, 200m) → 200m
    let (value, unit) = sheet.evaluate_formula("=IF(0, A1, A2)").unwrap();
    assert_eq!(value, CellValue::Number(200.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_if_with_comparison() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 4),
            Cell::new(200.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // IF(GT(A1, A2), A3, A4) → IF(10m > 5m, 100m, 200m) → 100m
    let (value, unit) = sheet.evaluate_formula("=IF(GT(A1, A2), A3, A4)").unwrap();
    assert_eq!(value, CellValue::Number(100.0));
    assert_eq!(unit.canonical(), "m");

    // IF(LT(A1, A2), A3, A4) → IF(10m < 5m, 100m, 200m) → 200m
    let (value, unit) = sheet.evaluate_formula("=IF(LT(A1, A2), A3, A4)").unwrap();
    assert_eq!(value, CellValue::Number(200.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_and_function_all_true() {
    let sheet = Sheet::new();

    // AND(1, 1, 1) → 1.0
    let (value, unit) = sheet.evaluate_formula("=AND(1, 1, 1)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_and_function_one_false() {
    let sheet = Sheet::new();

    // AND(1, 0, 1) → 0.0
    let (value, unit) = sheet.evaluate_formula("=AND(1, 0, 1)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_and_function_all_false() {
    let sheet = Sheet::new();

    // AND(0, 0, 0) → 0.0
    let (value, unit) = sheet.evaluate_formula("=AND(0, 0, 0)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_or_function_all_true() {
    let sheet = Sheet::new();

    // OR(1, 1, 1) → 1.0
    let (value, unit) = sheet.evaluate_formula("=OR(1, 1, 1)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_or_function_one_true() {
    let sheet = Sheet::new();

    // OR(0, 1, 0) → 1.0
    let (value, unit) = sheet.evaluate_formula("=OR(0, 1, 0)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_or_function_all_false() {
    let sheet = Sheet::new();

    // OR(0, 0, 0) → 0.0
    let (value, unit) = sheet.evaluate_formula("=OR(0, 0, 0)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_not_function_true() {
    let sheet = Sheet::new();

    // NOT(1) → 0.0
    let (value, unit) = sheet.evaluate_formula("=NOT(1)").unwrap();
    assert_eq!(value, CellValue::Number(0.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_not_function_false() {
    let sheet = Sheet::new();

    // NOT(0) → 1.0
    let (value, unit) = sheet.evaluate_formula("=NOT(0)").unwrap();
    assert_eq!(value, CellValue::Number(1.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_complex_logical_expression() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(5.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(15.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // AND(GT(A1, A2), LT(A1, A3)) → AND(10 > 5, 10 < 15) → AND(1, 1) → 1.0
    let (value, _) = sheet
        .evaluate_formula("=AND(GT(A1, A2), LT(A1, A3))")
        .unwrap();
    assert_eq!(value, CellValue::Number(1.0));

    // OR(GT(A1, A3), LT(A2, A1)) → OR(10 > 15, 5 < 10) → OR(0, 1) → 1.0
    let (value, _) = sheet
        .evaluate_formula("=OR(GT(A1, A3), LT(A2, A1))")
        .unwrap();
    assert_eq!(value, CellValue::Number(1.0));

    // IF(AND(GT(A1, A2), LT(A1, A3)), A1, A3) → IF(1, 10m, 15m) → 10m
    let (value, unit) = sheet
        .evaluate_formula("=IF(AND(GT(A1, A2), LT(A1, A3)), A1, A3)")
        .unwrap();
    assert_eq!(value, CellValue::Number(10.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_nested_if() {
    let mut sheet = Sheet::new();

    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::dimensionless()),
        )
        .unwrap();

    // IF(GT(A1, 5), IF(GT(A1, 15), 100, 50), 0)
    // A1=10 → GT(10, 5)=1 → GT(10, 15)=0 → 50
    let (value, _) = sheet
        .evaluate_formula("=IF(GT(A1, 5), IF(GT(A1, 15), 100, 50), 0)")
        .unwrap();
    assert_eq!(value, CellValue::Number(50.0));
}

#[test]
fn test_median_function() {
    let sheet = Sheet::new();

    // MEDIAN(1, 2, 3, 4, 5) = 3
    let (value, unit) = sheet.evaluate_formula("=MEDIAN(1, 2, 3, 4, 5)").unwrap();

    assert_eq!(value, CellValue::Number(3.0));
    assert!(unit.is_dimensionless());
}

#[test]
fn test_median_with_units() {
    let mut sheet = Sheet::new();

    // Set up cells with units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(200.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(300.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    // MEDIAN(A1:A3) = 200m
    let (value, unit) = sheet.evaluate_formula("=MEDIAN(A1:A3)").unwrap();

    assert_eq!(value, CellValue::Number(200.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_median_with_conversion() {
    let mut sheet = Sheet::new();

    // 1m, 200cm, 3m → should convert 200cm to 2m → median is 2m
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(1.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(200.0, Unit::simple("cm", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(3.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    let (value, unit) = sheet.evaluate_formula("=MEDIAN(A1:A3)").unwrap();

    assert_eq!(value, CellValue::Number(2.0));
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_median_even_count() {
    let sheet = Sheet::new();

    // MEDIAN(1, 2, 3, 4) = 2.5
    let (value, _) = sheet.evaluate_formula("=MEDIAN(1, 2, 3, 4)").unwrap();

    assert_eq!(value, CellValue::Number(2.5));
}

#[test]
fn test_stdev_function() {
    let sheet = Sheet::new();

    // Test standard deviation with known values
    // For [2, 4, 4, 4, 5, 5, 7, 9], sample stdev (n-1) ≈ 2.138
    let (value, _) = sheet
        .evaluate_formula("=STDEV(2, 4, 4, 4, 5, 5, 7, 9)")
        .unwrap();

    // Standard deviation should be approximately 2.138
    if let CellValue::Number(num) = value {
        assert!((num - 2.138).abs() < 0.01);
    } else {
        panic!("Expected numeric value");
    }
}

#[test]
fn test_stdev_with_units() {
    let mut sheet = Sheet::new();

    // Set up cells with units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(200.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(300.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    let (value, unit) = sheet.evaluate_formula("=STDEV(A1:A3)").unwrap();

    // Standard deviation of [100, 200, 300] ≈ 100
    if let CellValue::Number(num) = value {
        assert!((num - 100.0).abs() < 1.0);
    } else {
        panic!("Expected numeric value");
    }
    assert_eq!(unit.canonical(), "m");
}

#[test]
fn test_var_function() {
    let sheet = Sheet::new();

    // Variance of [2, 4, 4, 4, 5, 5, 7, 9], sample variance (n-1) ≈ 4.571
    let (value, _) = sheet
        .evaluate_formula("=VAR(2, 4, 4, 4, 5, 5, 7, 9)")
        .unwrap();

    // Variance should be approximately 4.571
    if let CellValue::Number(num) = value {
        assert!((num - 4.571).abs() < 0.01);
    } else {
        panic!("Expected numeric value");
    }
}

#[test]
fn test_var_squared_units() {
    let mut sheet = Sheet::new();

    // Variance of meters should have m² units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(1.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(2.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(3.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();

    let (value, unit) = sheet.evaluate_formula("=VAR(A1:A3)").unwrap();

    // Sample variance (n-1) of [1, 2, 3] = 1.0
    if let CellValue::Number(num) = value {
        assert!((num - 1.0).abs() < 0.01);
    } else {
        panic!("Expected numeric value");
    }

    // Unit should be m² (squared)
    let canonical = unit.canonical();
    assert!(
        canonical.contains("m")
            && (canonical.contains("²") || canonical.contains("^2") || canonical.contains("2"))
    );
}

#[test]
fn test_var_with_units() {
    let mut sheet = Sheet::new();

    // Set up cells with units
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(10.0, Unit::simple("kg", BaseDimension::Mass)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(20.0, Unit::simple("kg", BaseDimension::Mass)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 3),
            Cell::new(30.0, Unit::simple("kg", BaseDimension::Mass)),
        )
        .unwrap();

    let (value, unit) = sheet.evaluate_formula("=VAR(A1:A3)").unwrap();

    // Sample variance (n-1) of [10, 20, 30] = 100.0
    if let CellValue::Number(num) = value {
        assert!((num - 100.0).abs() < 0.1);
    } else {
        panic!("Expected numeric value");
    }

    // Unit should be kg² (squared)
    let canonical = unit.canonical();
    assert!(canonical.contains("kg"));
}

#[test]
fn test_median_error_empty() {
    let sheet = Sheet::new();

    // MEDIAN with no arguments should fail
    let result = sheet.evaluate_formula("=MEDIAN()");
    assert!(result.is_err());
}

#[test]
fn test_stdev_error_insufficient_values() {
    let sheet = Sheet::new();

    // STDEV requires at least 2 values
    let result = sheet.evaluate_formula("=STDEV(5)");
    assert!(result.is_err());
}

#[test]
fn test_var_error_insufficient_values() {
    let sheet = Sheet::new();

    // VAR requires at least 2 values
    let result = sheet.evaluate_formula("=VAR(5)");
    assert!(result.is_err());
}

#[test]
fn test_median_incompatible_units() {
    let mut sheet = Sheet::new();

    // Mix meters and kilograms (incompatible)
    sheet
        .set(
            CellAddr::new("A", 1),
            Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
        )
        .unwrap();
    sheet
        .set(
            CellAddr::new("A", 2),
            Cell::new(200.0, Unit::simple("kg", BaseDimension::Mass)),
        )
        .unwrap();

    // Incompatible units fail soft: raw numbers, dimensionless, with a warning.
    let result = sheet
        .evaluate_formula_result("=MEDIAN(A1:A2)", None)
        .unwrap();
    assert_eq!(result.as_number(), Some(150.0));
    assert!(result.unit.is_dimensionless());
    assert!(result.warning.is_some());
}

#[test]
fn get_range_lists_stored_cells_row_by_row_without_visiting_the_rectangle() {
    let mut sheet = Sheet::new();
    for addr in ["C2", "A3", "B1", "ZZ9000", "AAAA1"] {
        sheet
            .set(
                CellAddr::parse(addr).unwrap(),
                Cell::new(1.0, Unit::dimensionless()),
            )
            .unwrap();
    }
    // Not canonical, so no rectangle reaches it (as before: ranges list
    // upper-case addresses).
    sheet
        .set(CellAddr::new("b", 2), Cell::new(1.0, Unit::dimensionless()))
        .unwrap();
    fn listed(sheet: &Sheet, a: &str, b: &str) -> Vec<String> {
        sheet
            .get_range(&CellAddr::parse(a).unwrap(), &CellAddr::parse(b).unwrap())
            .into_iter()
            .map(|(addr, _)| addr.to_string())
            .collect()
    }
    assert_eq!(
        listed(&sheet, "A1", "ZZZ9999"),
        ["B1", "C2", "A3", "ZZ9000"]
    );
    assert_eq!(listed(&sheet, "C3", "A1"), ["B1", "C2", "A3"]);
    assert_eq!(listed(&sheet, "B2", "B9999"), Vec::<String>::new());

    sheet.remove(&CellAddr::new("C", 2));
    sheet.insert_row_before(1).unwrap();
    assert_eq!(listed(&sheet, "A1", "ZZZ9999"), ["B2", "A4", "ZZ9001"]);
}

#[test]
fn a_range_is_one_dependency_and_covers_cells_created_later() {
    let mut sheet = Sheet::new();
    let formula = CellAddr::new("B", 1);
    sheet
        .set(formula.clone(), Cell::with_formula("=SUM(A1:A1000000)"))
        .unwrap();
    assert_eq!(sheet.dependency_edge_count(), 1);
    sheet
        .set(
            CellAddr::new("A", 777_777),
            Cell::new(4.0, Unit::dimensionless()),
        )
        .unwrap();
    sheet.recalculate(&[CellAddr::new("A", 777_777)]).unwrap();
    assert_eq!(sheet.get(&formula).unwrap().as_number(), Some(4.0));
}
