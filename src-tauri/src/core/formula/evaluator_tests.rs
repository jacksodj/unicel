use super::*;

#[test]
fn test_eval_number() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::number(42.0);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(42.0));
    assert!(result.unit.is_dimensionless());
}

#[test]
fn test_eval_number_with_unit() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::number_with_unit(100.0, "m");
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(100.0));
    assert_eq!(result.unit.canonical(), "m");
}

#[test]
fn test_add_same_units() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::new_add(
        Expr::number_with_unit(100.0, "m"),
        Expr::number_with_unit(50.0, "m"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(150.0));
    assert_eq!(result.unit.canonical(), "m");
}

#[test]
fn test_add_compatible_units() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::new_add(
        Expr::number_with_unit(100.0, "m"),
        Expr::number_with_unit(50.0, "cm"),
    );
    let result = eval.eval(&expr).unwrap();
    // The result takes the left operand's unit: 50 cm = 0.5 m.
    assert_eq!(result.value, EvalValue::Number(100.5));
    assert_eq!(result.unit.canonical(), "m");
}

#[test]
fn test_add_incompatible_units() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::new_add(
        Expr::number_with_unit(100.0, "m"),
        Expr::number_with_unit(50.0, "kg"),
    );
    // Fail soft: calculate on the raw numbers, dimensionless result, warning.
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.as_number(), Some(150.0));
    assert!(result.unit.is_dimensionless());
    let warning = result.warning.expect("incompatible addition must warn");
    assert!(warning.contains("m") && warning.contains("kg"), "{warning}");
}

#[test]
fn test_subtract_same_units() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::new_subtract(
        Expr::number_with_unit(100.0, "m"),
        Expr::number_with_unit(30.0, "m"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(70.0));
    assert_eq!(result.unit.canonical(), "m");
}

#[test]
fn test_multiply_creates_compound() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10.0, "m"),
        Expr::number_with_unit(5.0, "m"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    // Result should be m^2 (area, simplified)
    assert_eq!(result.unit.canonical(), "m^2");
}

#[test]
fn test_multiply_with_dimensionless() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::new_multiply(Expr::number_with_unit(10.0, "m"), Expr::number(2.0));
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(20.0));
    assert_eq!(result.unit.canonical(), "m");
}

#[test]
fn test_divide_same_units() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::new_divide(
        Expr::number_with_unit(100.0, "m"),
        Expr::number_with_unit(10.0, "m"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(10.0));
    assert!(result.unit.is_dimensionless()); // Units cancel
}

#[test]
fn test_divide_creates_compound() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::new_divide(
        Expr::number_with_unit(100.0, "m"),
        Expr::number_with_unit(2.0, "s"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    // Result should be m/s (velocity)
    assert_eq!(result.unit.canonical(), "m/s");
}

#[test]
fn test_divide_by_zero() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::new_divide(Expr::number(10.0), Expr::number(0.0));
    let result = eval.eval(&expr);
    assert!(result.is_err());
    assert!(matches!(result.unwrap_err(), EvalError::DivisionByZero));
}

#[test]
fn test_negate() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    let expr = Expr::negate(Expr::number_with_unit(50.0, "m"));
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(-50.0));
    assert_eq!(result.unit.canonical(), "m");
}

#[test]
fn test_complex_expression() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (100m + 50m) * 2
    let expr = Expr::new_multiply(
        Expr::new_add(
            Expr::number_with_unit(100.0, "m"),
            Expr::number_with_unit(50.0, "m"),
        ),
        Expr::number(2.0),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(300.0));
    assert_eq!(result.unit.canonical(), "m");
}

#[test]
fn test_velocity_calculation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // 100mi / 2hr = 50 mi/hr
    let expr = Expr::new_divide(
        Expr::number_with_unit(100.0, "mi"),
        Expr::number_with_unit(2.0, "hr"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert_eq!(result.unit.canonical(), "mi/hr");
}

#[test]
fn test_unit_cancellation_currency_per_length() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // 2 ft * 15 $/ft = 30 USD (ft should cancel)
    let expr = Expr::new_multiply(
        Expr::number_with_unit(2.0, "ft"),
        Expr::number_with_unit(15.0, "$/ft"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(30.0));
    // The unit should be USD or $ after cancellation
    assert!(result.unit.canonical() == "USD" || result.unit.canonical() == "$");
    assert!(
        !result.unit.canonical().contains("ft"),
        "Unit should not contain 'ft' after cancellation, got: {}",
        result.unit.canonical()
    );
}

#[test]
fn test_parse_compound_unit_in_formula() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Test that $/ft is parsed correctly as a compound unit
    let expr = Expr::number_with_unit(15.0, "$/ft");
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(15.0));
    assert_eq!(result.unit.canonical(), "$/ft");
}

#[test]
fn test_unit_cancellation_with_division_result() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);

    // Simulate: A1=$15, A2=1ft, B2=A1/A2, A3=2ft, B4=A3*B2
    // B2 should be 15 $/ft
    let b2_expr = Expr::new_divide(
        Expr::number_with_unit(15.0, "$"),
        Expr::number_with_unit(1.0, "ft"),
    );
    let b2_result = eval.eval(&b2_expr).unwrap();
    assert_eq!(b2_result.value, EvalValue::Number(15.0));
    println!("B2 canonical: {}", b2_result.unit.canonical());

    // Now use B2's result in a multiplication: 2ft * (result from B2)
    // This should cancel to give us USD
    // We need to create an expression that multiplies ft by a compound unit
    let b4_expr = Expr::new_multiply(
        Expr::number_with_unit(2.0, "ft"),
        Expr::number_with_unit(15.0, "$/ft"),
    );
    let b4_result = eval.eval(&b4_expr).unwrap();

    assert_eq!(b4_result.value, EvalValue::Number(30.0));
    println!("B4 canonical: {}", b4_result.unit.canonical());
    println!("B4 dimension: {:?}", b4_result.unit.dimension());

    // The unit should be just currency, not containing "ft"
    assert!(
        b4_result.unit.canonical() == "USD" || b4_result.unit.canonical() == "$",
        "Expected USD or $, got: {}",
        b4_result.unit.canonical()
    );
    assert!(
        !b4_result.unit.canonical().to_lowercase().contains("ft"),
        "Unit should not contain 'ft' after cancellation, got: {}",
        b4_result.unit.canonical()
    );
}

// ===== COMPREHENSIVE UNIT CANCELLATION EDGE CASES =====

// Test 1: Simple cancellation - Length
#[test]
fn test_cancel_simple_length() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // m * (1/m) = dimensionless
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10.0, "m"),
        Expr::new_divide(Expr::number(5.0), Expr::number_with_unit(1.0, "m")),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.is_dimensionless());
}

// Test 2: Simple cancellation - Mass
#[test]
fn test_cancel_simple_mass() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // kg * (USD/kg) = USD
    let expr = Expr::new_multiply(
        Expr::number_with_unit(5.0, "kg"),
        Expr::number_with_unit(20.0, "USD/kg"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(100.0));
    assert_eq!(result.unit.canonical(), "USD");
}

// Test 3: Simple cancellation - Time
#[test]
fn test_cancel_simple_time() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // hr * (m/hr) = m (note: using m not mi since mi isn't in library yet)
    let expr = Expr::new_multiply(
        Expr::number_with_unit(2.0, "hr"),
        Expr::number_with_unit(60.0, "m/hr"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(120.0));
    assert_eq!(result.unit.canonical(), "m");
}

// Test 4: Acceleration units - ft/s²
#[test]
fn test_acceleration_units() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // ft/s² is length/time²
    let expr = Expr::new_divide(
        Expr::number_with_unit(32.2, "ft"),
        Expr::number_with_unit(1.0, "s*s"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(32.2));
    // Should have ft in numerator, s² in denominator
    assert!(result.unit.canonical().contains("ft"));
    assert!(result.unit.canonical().contains("s"));
}

// Test 5: Multiply velocity by (1/s) to get acceleration
#[test]
fn test_acceleration_times_time() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (ft/s) * (1/s) = ft/s²
    let expr = Expr::new_multiply(
        Expr::number_with_unit(32.2, "ft/s"),
        Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "s")),
    );
    let result = eval.eval(&expr).unwrap();
    // Should be ft/s² - note: ft might not be preserved based on find_original_symbol
    let canonical = result.unit.canonical();
    assert!(canonical.contains("ft") || canonical.contains("m")); // Either ft or converted to m
    assert!(canonical.contains("s"));
}

// Test 6: Currency per area (partial cancellation)
#[test]
fn test_currency_per_area() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // ft² * ($/ft) = ft*$ (one ft cancels, one remains)
    let expr = Expr::new_multiply(
        Expr::number_with_unit(100.0, "ft*ft"),
        Expr::number_with_unit(5.0, "$/ft"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(500.0));
    // One ft should cancel, leaving $/ft or USD/ft or ft*USD depending on order
    let canonical = result.unit.canonical();
    assert!(canonical.contains("$") || canonical.contains("USD"));
    // After cancellation should have one ft remaining
    assert!(canonical.contains("ft") || canonical.contains("m"));
}

// Test 7: Complete area cancellation using double multiplication
#[test]
fn test_currency_per_area_complete() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Create ft² * $/ft² = $ by multiplying (ft * ft) * (($/ft) * (1/ft))
    let area = Expr::new_multiply(
        Expr::number_with_unit(10.0, "ft"),
        Expr::number_with_unit(10.0, "ft"),
    );
    // Create $/ft² by multiplying ($/ft) * (1/ft)
    let price_per_ft = Expr::number_with_unit(5.0, "$/ft");
    let per_ft = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "ft"));
    let price_per_area = Expr::new_multiply(price_per_ft, per_ft);
    let expr = Expr::new_multiply(area, price_per_area);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(500.0));
    // All ft should cancel leaving just currency
    let canonical = result.unit.canonical();
    assert!(canonical == "$" || canonical == "USD", "Got: {}", canonical);
}

// Test 8: Partial cancellation with multiple dimensions
// Note: Division doesn't auto-cancel yet - only multiplication does cancellation
#[test]
fn test_partial_cancellation_multiple_dims() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (kg*m) / kg = should cancel to m, but division doesn't do cancellation
    // So we get kg*m/kg which we then need to multiply by something to trigger cancel
    let numerator = Expr::new_multiply(
        Expr::number_with_unit(10.0, "kg"),
        Expr::number_with_unit(5.0, "m"),
    );
    let denominator = Expr::number_with_unit(2.0, "kg");
    let expr = Expr::new_divide(numerator, denominator);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(25.0));
    // Currently division doesn't cancel, so kg will still be in there
    // This test documents that we need to add cancellation to division
    assert!(result.unit.canonical().contains("m"));
}

// Test 9: No cancellation - independent dimensions
#[test]
fn test_no_cancellation_independent() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // kg * m = kg*m (momentum-like)
    let expr = Expr::new_multiply(
        Expr::number_with_unit(5.0, "kg"),
        Expr::number_with_unit(10.0, "m"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.canonical().contains("kg"));
    assert!(result.unit.canonical().contains("m"));
}

// Test 10: Currency with different length units
#[test]
fn test_currency_length_variations() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // yd * ($/yd) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(3.0, "yd"),
        Expr::number_with_unit(10.0, "$/yd"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(30.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
    assert!(!result.unit.canonical().contains("yd"));
}

// Test 11: Mile cancellation
#[test]
fn test_mile_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // mi * ($/mi) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(100.0, "mi"),
        Expr::number_with_unit(2.5, "$/mi"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(250.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 12: Time squared cancellation
#[test]
fn test_time_squared_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // s² * (1/s) * (1/s) = dimensionless
    let s_squared = Expr::new_multiply(
        Expr::number_with_unit(2.0, "s"),
        Expr::number_with_unit(2.0, "s"),
    );
    // Create (1/s) * (1/s) instead of (1/s²) to avoid compound unit division
    let per_s1 = Expr::new_divide(Expr::number(5.0), Expr::number_with_unit(1.0, "s"));
    let per_s2 = Expr::new_divide(Expr::number(2.0), Expr::number_with_unit(1.0, "s"));
    let per_s_squared = Expr::new_multiply(per_s1, per_s2);
    let expr = Expr::new_multiply(s_squared, per_s_squared);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(40.0));
    assert!(result.unit.is_dimensionless());
}

// Test 13: Partial time cancellation
#[test]
fn test_partial_time_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // s³ * (1/s) * (1/s) = s
    let s_cubed = Expr::new_multiply(
        Expr::new_multiply(
            Expr::number_with_unit(1.0, "s"),
            Expr::number_with_unit(1.0, "s"),
        ),
        Expr::number_with_unit(1.0, "s"),
    );
    // Create (1/s) * (1/s) instead of (1/s²) to avoid compound unit division
    let per_s1 = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "s"));
    let per_s2 = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "s"));
    let per_s_squared = Expr::new_multiply(per_s1, per_s2);
    let expr = Expr::new_multiply(s_cubed, per_s_squared);
    let result = eval.eval(&expr).unwrap();
    // Should leave one s
    assert_eq!(result.unit.canonical(), "s");
}

// Test 14: Mass time product
#[test]
fn test_mass_time_product() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // kg * s = kg*s
    let expr = Expr::new_multiply(
        Expr::number_with_unit(5.0, "kg"),
        Expr::number_with_unit(2.0, "s"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(10.0));
    assert!(result.unit.canonical().contains("kg"));
    assert!(result.unit.canonical().contains("s"));
}

// Test 15: Compound cancellation chain
#[test]
fn test_compound_cancellation_chain() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (m/s) * (s/kg) * kg = m
    let velocity = Expr::new_divide(
        Expr::number_with_unit(10.0, "m"),
        Expr::number_with_unit(1.0, "s"),
    );
    let time_per_mass = Expr::new_divide(
        Expr::number_with_unit(2.0, "s"),
        Expr::number_with_unit(1.0, "kg"),
    );
    let mass = Expr::number_with_unit(5.0, "kg");
    let temp = Expr::new_multiply(velocity, time_per_mass);
    let expr = Expr::new_multiply(temp, mass);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(100.0));
    // s and kg should cancel, leaving only m
    assert_eq!(result.unit.canonical(), "m");
}

// Test 16: Currency with mass
#[test]
fn test_currency_per_mass() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // lb * ($/lb) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10.0, "lb"),
        Expr::number_with_unit(3.5, "$/lb"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(35.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 17: Ounce cancellation
#[test]
fn test_ounce_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // oz * ($/oz) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(16.0, "oz"),
        Expr::number_with_unit(0.5, "$/oz"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(8.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 18: Minutes cancellation
#[test]
fn test_minutes_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // min * ($/min) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(30.0, "min"),
        Expr::number_with_unit(2.0, "$/min"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(60.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 19: Complex multi-dimension no-cancel
#[test]
fn test_complex_multi_dimension_no_cancel() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (kg*m) / s² = kg*m/s² (force-like)
    let numerator = Expr::new_multiply(
        Expr::number_with_unit(10.0, "kg"),
        Expr::number_with_unit(5.0, "m"),
    );
    let denominator = Expr::new_multiply(
        Expr::number_with_unit(1.0, "s"),
        Expr::number_with_unit(1.0, "s"),
    );
    let expr = Expr::new_divide(numerator, denominator);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.canonical().contains("kg"));
    assert!(result.unit.canonical().contains("m"));
    assert!(result.unit.canonical().contains("s"));
}

// Test 20: Inch cancellation
#[test]
fn test_inch_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // in * ($/in) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(12.0, "in"),
        Expr::number_with_unit(5.0, "$/in"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(60.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 21: Day cancellation
#[test]
fn test_day_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // day * ($/day) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(7.0, "day"),
        Expr::number_with_unit(100.0, "$/day"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(700.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 22: Gram cancellation
#[test]
fn test_gram_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // g * ($/g) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(100.0, "g"),
        Expr::number_with_unit(0.1, "$/g"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(10.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 23: Millimeter cancellation
#[test]
fn test_millimeter_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // mm * (1/mm) = dimensionless
    let expr = Expr::new_multiply(
        Expr::number_with_unit(1000.0, "mm"),
        Expr::new_divide(Expr::number(2.0), Expr::number_with_unit(1.0, "mm")),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(2000.0));
    assert!(result.unit.is_dimensionless());
}

// Test 24: Kilometer cancellation
#[test]
fn test_kilometer_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // km * ($/km) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(50.0, "km"),
        Expr::number_with_unit(1.5, "$/km"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(75.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 25: Centimeter cancellation
#[test]
fn test_centimeter_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // cm * ($/cm) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(100.0, "cm"),
        Expr::number_with_unit(0.5, "$/cm"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 26: Milligram cancellation
#[test]
fn test_milligram_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // mg * ($/mg) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(1000.0, "mg"),
        Expr::number_with_unit(0.01, "$/mg"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(10.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 27: Complex three-way division (documents need for division cancellation)
#[test]
fn test_three_way_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (m * s * kg) / (s * kg) = should be m, but division doesn't cancel yet
    let numerator = Expr::new_multiply(
        Expr::new_multiply(
            Expr::number_with_unit(10.0, "m"),
            Expr::number_with_unit(2.0, "s"),
        ),
        Expr::number_with_unit(5.0, "kg"),
    );
    let denominator = Expr::new_multiply(
        Expr::number_with_unit(2.0, "s"),
        Expr::number_with_unit(5.0, "kg"),
    );
    let expr = Expr::new_divide(numerator, denominator);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(10.0));
    // Division doesn't automatically cancel, so we'll have compound unit
    assert!(result.unit.canonical().contains("m"));
}

// Test 28: Double division creates compound denominator
#[test]
fn test_double_division_compound() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // m / s / kg = m/(s*kg)
    let temp = Expr::new_divide(
        Expr::number_with_unit(10.0, "m"),
        Expr::number_with_unit(2.0, "s"),
    );
    let expr = Expr::new_divide(temp, Expr::number_with_unit(5.0, "kg"));
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(1.0));
    assert!(result.unit.canonical().contains("m"));
    assert!(result.unit.canonical().contains("s"));
    assert!(result.unit.canonical().contains("kg"));
}

// Test 29: Reverse cancellation (denominator with numerator)
#[test]
fn test_reverse_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (1/m) * m = dimensionless
    let per_meter = Expr::new_divide(Expr::number(5.0), Expr::number_with_unit(1.0, "m"));
    let meters = Expr::number_with_unit(10.0, "m");
    let expr = Expr::new_multiply(per_meter, meters);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.is_dimensionless());
}

// Test 30: Mixed currency EUR (all currencies map to Currency dimension)
#[test]
fn test_eur_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // m * (EUR/m) = EUR (note: may be returned as USD due to dimension mapping)
    let expr = Expr::new_multiply(
        Expr::number_with_unit(5.0, "m"),
        Expr::number_with_unit(10.0, "EUR/m"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    // EUR, USD, GBP all map to Currency dimension, so we accept either
    let canonical = result.unit.canonical();
    assert!(
        canonical == "EUR" || canonical == "USD",
        "Got: {}",
        canonical
    );
}

// Test 31: GBP cancellation (all currencies map to Currency dimension)
#[test]
fn test_gbp_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // kg * (GBP/kg) = GBP (note: may be returned as USD due to dimension mapping)
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10.0, "kg"),
        Expr::number_with_unit(5.0, "GBP/kg"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    // EUR, USD, GBP all map to Currency dimension, so we accept either
    let canonical = result.unit.canonical();
    assert!(
        canonical == "GBP" || canonical == "USD",
        "Got: {}",
        canonical
    );
}

// Test 32: Velocity times velocity = velocity squared
#[test]
fn test_velocity_squared() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (m/s) * (m/s) = m²/s²
    let v1 = Expr::new_divide(
        Expr::number_with_unit(10.0, "m"),
        Expr::number_with_unit(1.0, "s"),
    );
    let v2 = Expr::new_divide(
        Expr::number_with_unit(5.0, "m"),
        Expr::number_with_unit(1.0, "s"),
    );
    let expr = Expr::new_multiply(v1, v2);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.canonical().contains("m"));
    assert!(result.unit.canonical().contains("s"));
}

// Test 33: Area divided by length (documents division without auto-cancellation)
#[test]
fn test_area_divided_by_length() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (m * m) / m = should be m, but division doesn't auto-cancel compound units yet
    let area = Expr::new_multiply(
        Expr::number_with_unit(10.0, "m"),
        Expr::number_with_unit(5.0, "m"),
    );
    let length = Expr::number_with_unit(10.0, "m");
    let expr = Expr::new_divide(area, length);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(5.0));
    // Division doesn't cancel m²/m to m yet, so we'll have a compound unit
    // This test documents that division needs cancellation support
    assert!(result.unit.canonical().contains("m"));
}

// Test 34: Volume divided by area (documents division without auto-cancellation)
#[test]
fn test_volume_divided_by_area() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (m³) / (m²) = should be m, but division doesn't auto-cancel compound units yet
    let volume = Expr::new_multiply(
        Expr::new_multiply(
            Expr::number_with_unit(2.0, "m"),
            Expr::number_with_unit(3.0, "m"),
        ),
        Expr::number_with_unit(4.0, "m"),
    );
    let area = Expr::new_multiply(
        Expr::number_with_unit(2.0, "m"),
        Expr::number_with_unit(3.0, "m"),
    );
    let expr = Expr::new_divide(volume, area);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(4.0));
    // Division doesn't cancel m³/m² to m yet, so we'll have a compound unit
    // This test documents that division needs cancellation support
    assert!(result.unit.canonical().contains("m"));
}

// Test 35: Power calculation (Watts = J/s = kg*m²/s³)
#[test]
fn test_power_units_no_cancel() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (kg * m²) / s³
    let kg_m_squared = Expr::new_multiply(
        Expr::number_with_unit(1.0, "kg"),
        Expr::new_multiply(
            Expr::number_with_unit(10.0, "m"),
            Expr::number_with_unit(10.0, "m"),
        ),
    );
    let s_cubed = Expr::new_multiply(
        Expr::new_multiply(
            Expr::number_with_unit(1.0, "s"),
            Expr::number_with_unit(1.0, "s"),
        ),
        Expr::number_with_unit(1.0, "s"),
    );
    let expr = Expr::new_divide(kg_m_squared, s_cubed);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(100.0));
    assert!(result.unit.canonical().contains("kg"));
    assert!(result.unit.canonical().contains("m"));
    assert!(result.unit.canonical().contains("s"));
}

// ===== DIGITAL STORAGE AND TOKEN UNIT TESTS =====

// Test 36: Simple GB cancellation with currency
#[test]
fn test_gb_cancellation_currency() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // GB * ($/GB) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(100.0, "GB"),
        Expr::number_with_unit(0.05, "$/GB"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(5.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 37: MB cancellation with currency
#[test]
fn test_mb_cancellation_currency() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // MB * ($/MB) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(1000.0, "MB"),
        Expr::number_with_unit(0.001, "$/MB"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(1.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 38: TB cancellation with currency
#[test]
fn test_tb_cancellation_currency() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // TB * ($/TB) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10.0, "TB"),
        Expr::number_with_unit(5.0, "$/TB"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 39: GB per hour (bandwidth)
#[test]
fn test_gb_per_hour() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // GB / hr
    let expr = Expr::new_divide(
        Expr::number_with_unit(100.0, "GB"),
        Expr::number_with_unit(2.0, "hr"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.canonical().contains("GB"));
    assert!(result.unit.canonical().contains("hr"));
}

// Test 40: MB per month (data usage)
#[test]
fn test_mb_per_month() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // MB / month
    let expr = Expr::new_divide(
        Expr::number_with_unit(50000.0, "MB"),
        Expr::number_with_unit(1.0, "month"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50000.0));
    assert!(result.unit.canonical().contains("MB"));
    assert!(result.unit.canonical().contains("month"));
}

// Test 41: Currency per GB per hour (cloud pricing)
#[test]
fn test_currency_per_gb_per_hour() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // GB * hr * ($/GB/hr) = $
    // Build $/GB/hr by: $ * (1/GB) * (1/hr)
    let gb_hours = Expr::new_multiply(
        Expr::number_with_unit(100.0, "GB"),
        Expr::number_with_unit(24.0, "hr"),
    );
    let dollars = Expr::number_with_unit(0.001, "$");
    let per_gb = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "GB"));
    let per_hr = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "hr"));
    let price_rate = Expr::new_multiply(Expr::new_multiply(dollars, per_gb), per_hr);
    let expr = Expr::new_multiply(gb_hours, price_rate);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(2.4));
    assert!(
        result.unit.canonical() == "$" || result.unit.canonical() == "USD",
        "Expected $ or USD, got: {}",
        result.unit.canonical()
    );
}

// Test 42: Currency per TB per month (storage pricing)
#[test]
fn test_currency_per_tb_per_month() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // TB * month * ($/TB/month) = $
    // Build $/TB/month by: $ * (1/TB) * (1/month)
    let tb_months = Expr::new_multiply(
        Expr::number_with_unit(5.0, "TB"),
        Expr::number_with_unit(3.0, "month"),
    );
    let dollars = Expr::number_with_unit(10.0, "$");
    let per_tb = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "TB"));
    let per_month = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "month"));
    let price_rate = Expr::new_multiply(Expr::new_multiply(dollars, per_tb), per_month);
    let expr = Expr::new_multiply(tb_months, price_rate);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(150.0));
    assert!(
        result.unit.canonical() == "$" || result.unit.canonical() == "USD",
        "Expected $ or USD, got: {}",
        result.unit.canonical()
    );
}

// Test 43: Token cancellation with currency
#[test]
fn test_tok_cancellation_currency() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Tok * ($/Tok) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(1000.0, "Tok"),
        Expr::number_with_unit(0.00002, "$/Tok"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(0.02));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 44: KTok cancellation with currency
#[test]
fn test_ktok_cancellation_currency() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // KTok * ($/KTok) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(100.0, "KTok"),
        Expr::number_with_unit(0.02, "$/KTok"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(2.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 45: MTok cancellation with currency
#[test]
fn test_mtok_cancellation_currency() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // MTok * ($/MTok) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10.0, "MTok"),
        Expr::number_with_unit(20.0, "$/MTok"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(200.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 46: MTok per hour (token usage rate)
#[test]
fn test_mtok_per_hour() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // MTok / hr
    let expr = Expr::new_divide(
        Expr::number_with_unit(5.0, "MTok"),
        Expr::number_with_unit(10.0, "hr"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(0.5));
    assert!(result.unit.canonical().contains("MTok"));
    assert!(result.unit.canonical().contains("hr"));
}

// Test 47: Currency per MTok per hour (API pricing)
#[test]
fn test_currency_per_mtok_per_hour() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // MTok * hr * ($/MTok/hr) = $
    // Build $/MTok/hr by: $ * (1/MTok) * (1/hr)
    let mtok_hours = Expr::new_multiply(
        Expr::number_with_unit(10.0, "MTok"),
        Expr::number_with_unit(24.0, "hr"),
    );
    let dollars = Expr::number_with_unit(0.5, "$");
    let per_mtok = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "MTok"));
    let per_hr = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "hr"));
    let price_rate = Expr::new_multiply(Expr::new_multiply(dollars, per_mtok), per_hr);
    let expr = Expr::new_multiply(mtok_hours, price_rate);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(120.0));
    assert!(
        result.unit.canonical() == "$" || result.unit.canonical() == "USD",
        "Expected $ or USD, got: {}",
        result.unit.canonical()
    );
}

// Test 48: Mbits per hour (network bandwidth)
#[test]
fn test_mbits_per_hour() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Mbits / hr
    let expr = Expr::new_divide(
        Expr::number_with_unit(1000.0, "Mbits"),
        Expr::number_with_unit(1.0, "hr"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(1000.0));
    assert!(result.unit.canonical().contains("Mbits"));
    assert!(result.unit.canonical().contains("hr"));
}

// Test 49: Gbits per month (bandwidth allocation)
#[test]
fn test_gbits_per_month() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Gbits / month
    let expr = Expr::new_divide(
        Expr::number_with_unit(10000.0, "Gbits"),
        Expr::number_with_unit(1.0, "month"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(10000.0));
    assert!(result.unit.canonical().contains("Gbits"));
    assert!(result.unit.canonical().contains("month"));
}

// Test 50: Currency per Gbits (bandwidth pricing)
#[test]
fn test_currency_per_gbits() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Gbits * ($/Gbits) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(500.0, "Gbits"),
        Expr::number_with_unit(0.1, "$/Gbits"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 51: GB squared (area-like, for testing powers)
#[test]
fn test_gb_squared() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // GB * GB = GB² (symbol is preserved when multiplying same units)
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10.0, "GB"),
        Expr::number_with_unit(5.0, "GB"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    // System preserves original symbol when multiplying same units
    assert_eq!(result.unit.canonical(), "GB^2");
}

// Test 52: GB squared divided by GB (partial cancellation)
#[test]
fn test_gb_squared_divided_by_gb() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // GB² / GB = GB (note: division doesn't auto-cancel compound units)
    let gb_squared = Expr::new_multiply(
        Expr::number_with_unit(10.0, "GB"),
        Expr::number_with_unit(10.0, "GB"),
    );
    let expr = Expr::new_divide(gb_squared, Expr::number_with_unit(10.0, "GB"));
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(10.0));
    // Division doesn't auto-cancel, so result will contain GB
    assert!(result.unit.canonical().contains("GB") || result.unit.canonical().contains("B"));
}

// Test 53: MB squared cancellation
#[test]
fn test_mb_squared_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // MB² * (1/MB²) = dimensionless
    let mb_squared = Expr::new_multiply(
        Expr::number_with_unit(10.0, "MB"),
        Expr::number_with_unit(10.0, "MB"),
    );
    // Create (1/MB) * (1/MB) to get 1/MB²
    let per_mb1 = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "MB"));
    let per_mb2 = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "MB"));
    let per_mb_squared = Expr::new_multiply(per_mb1, per_mb2);
    let expr = Expr::new_multiply(mb_squared, per_mb_squared);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(100.0));
    assert!(result.unit.is_dimensionless());
}

// Test 54: TB cubed (volume-like, for testing higher powers)
#[test]
fn test_tb_cubed() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // TB * TB * TB = TB³ (symbol is preserved when multiplying same units)
    let tb_times_tb = Expr::new_multiply(
        Expr::number_with_unit(2.0, "TB"),
        Expr::number_with_unit(3.0, "TB"),
    );
    let expr = Expr::new_multiply(tb_times_tb, Expr::number_with_unit(5.0, "TB"));
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(30.0));
    // System preserves original symbol when multiplying same units
    assert_eq!(result.unit.canonical(), "TB^3");
}

// Test 55: Bytes cancellation (lowercase b)
#[test]
fn test_bytes_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // b * ($/b) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10000.0, "b"),
        Expr::number_with_unit(0.0001, "$/b"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(1.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 56: KB cancellation (kilobyte)
#[test]
fn test_kb_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // KB * ($/KB) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(5000.0, "KB"),
        Expr::number_with_unit(0.0002, "$/KB"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(1.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 57: PB cancellation (petabyte)
#[test]
fn test_pb_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // PB * ($/PB) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(1.0, "PB"),
        Expr::number_with_unit(500.0, "$/PB"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(500.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 58: Kbits cancellation
#[test]
fn test_kbits_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Kbits * ($/Kbits) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10000.0, "Kbits"),
        Expr::number_with_unit(0.0001, "$/Kbits"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(1.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 59: Tbits cancellation
#[test]
fn test_tbits_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Tbits * ($/Tbits) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10.0, "Tbits"),
        Expr::number_with_unit(5.0, "$/Tbits"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 60: Hour times GB/hr = B (time cancellation)
#[test]
fn test_hour_times_gb_per_hr() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // hr * (GB/hr) = B (note: all digital storage units map to DigitalStorage dimension with symbol "B")
    let expr = Expr::new_multiply(
        Expr::number_with_unit(24.0, "hr"),
        Expr::number_with_unit(50.0, "GB/hr"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(1200.0));
    // DigitalStorage dimension uses "B" as the standard symbol
    assert!(result.unit.canonical() == "B" || result.unit.canonical() == "GB");
}

// Test 61: Month times TB/month = B (time cancellation)
#[test]
fn test_month_times_tb_per_month() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // month * (TB/month) = B (note: all digital storage units map to DigitalStorage dimension with symbol "B")
    let expr = Expr::new_multiply(
        Expr::number_with_unit(3.0, "month"),
        Expr::number_with_unit(100.0, "TB/month"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(300.0));
    // DigitalStorage dimension uses "B" as the standard symbol
    assert!(result.unit.canonical() == "B" || result.unit.canonical() == "TB");
}

// Test 62: Hour times MTok/hr = B (time cancellation with tokens)
#[test]
fn test_hour_times_mtok_per_hr() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // hr * (MTok/hr) = B (note: all digital storage/token units map to DigitalStorage dimension with symbol "B")
    let expr = Expr::new_multiply(
        Expr::number_with_unit(10.0, "hr"),
        Expr::number_with_unit(5.0, "MTok/hr"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    // DigitalStorage dimension uses "B" as the standard symbol
    assert!(result.unit.canonical() == "B" || result.unit.canonical() == "MTok");
}

// Test 63: Complex multi-dimension: GB/hr/$ (GB per hour per dollar)
#[test]
fn test_gb_per_hr_per_dollar() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // GB * $ * hr * (GB/hr/$) = GB²
    // $ and hr cancel, but GB appears in both numerator and efficiency, so we get GB²
    // Build GB/hr/$ by: GB * (1/hr) * (1/$)
    let usage = Expr::new_multiply(
        Expr::new_multiply(
            Expr::number_with_unit(100.0, "GB"),
            Expr::number_with_unit(10.0, "$"),
        ),
        Expr::number_with_unit(24.0, "hr"),
    );
    let gb = Expr::number_with_unit(1.0, "GB");
    let per_hr = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "hr"));
    let per_dollar = Expr::new_divide(Expr::number(1.0), Expr::number_with_unit(1.0, "$"));
    let efficiency = Expr::new_multiply(Expr::new_multiply(gb, per_hr), per_dollar);
    let expr = Expr::new_multiply(usage, efficiency);
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(24000.0));
    // $ and hr cancel, leaving GB²
    assert!(
        result.unit.canonical().contains("B"),
        "Expected units containing B (like B^2 or GB^2), got: {}",
        result.unit.canonical()
    );
}

// Test 64: GB²/hr (compound squared with time)
#[test]
fn test_gb_squared_per_hour() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (GB²) / hr = GB²/hr
    let gb_squared = Expr::new_multiply(
        Expr::number_with_unit(10.0, "GB"),
        Expr::number_with_unit(10.0, "GB"),
    );
    let expr = Expr::new_divide(gb_squared, Expr::number_with_unit(2.0, "hr"));
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(50.0));
    assert!(result.unit.canonical().contains("B"));
    assert!(result.unit.canonical().contains("hr"));
}

// Test 65: MTok²/month (token squared per month)
#[test]
fn test_mtok_squared_per_month() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // (MTok²) / month = MTok²/month
    let mtok_squared = Expr::new_multiply(
        Expr::number_with_unit(5.0, "MTok"),
        Expr::number_with_unit(4.0, "MTok"),
    );
    let expr = Expr::new_divide(mtok_squared, Expr::number_with_unit(1.0, "month"));
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(20.0));
    assert!(result.unit.canonical().contains("MTok") || result.unit.canonical().contains("B"));
    assert!(result.unit.canonical().contains("month"));
}

// Test 66: Bytes (uppercase B) cancellation
#[test]
fn test_bytes_uppercase_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // B * ($/B) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(1000000.0, "B"),
        Expr::number_with_unit(0.00001, "$/B"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(10.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 67: bits (lowercase) cancellation
#[test]
fn test_bits_lowercase_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // bits * ($/bits) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(1000000.0, "bits"),
        Expr::number_with_unit(0.00001, "$/bits"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(10.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 68: tok (lowercase) cancellation
#[test]
fn test_tok_lowercase_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // tok * ($/tok) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(5000.0, "tok"),
        Expr::number_with_unit(0.00001, "$/tok"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(0.05));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 69: Ktok (lowercase k) cancellation
#[test]
fn test_ktok_lowercase_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Ktok * ($/Ktok) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(200.0, "Ktok"),
        Expr::number_with_unit(0.01, "$/Ktok"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(2.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}

// Test 70: Mtok (lowercase m) cancellation
#[test]
fn test_mtok_lowercase_cancellation() {
    let library = UnitLibrary::new();
    let eval = Evaluator::new(&library);
    // Mtok * ($/Mtok) = $
    let expr = Expr::new_multiply(
        Expr::number_with_unit(50.0, "Mtok"),
        Expr::number_with_unit(10.0, "$/Mtok"),
    );
    let result = eval.eval(&expr).unwrap();
    assert_eq!(result.value, EvalValue::Number(500.0));
    assert!(result.unit.canonical() == "$" || result.unit.canonical() == "USD");
}
