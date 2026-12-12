//! Unit algebra: multiplying, dividing, cancelling and raising units to powers.
//!
//! These are pure functions over [`Unit`] values and a [`UnitLibrary`]. The
//! formula evaluator uses them to derive the unit of a result; nothing here
//! knows about cells or formulas.

use super::{BaseDimension, Dimension, Unit, UnitLibrary};
use std::collections::HashMap;

/// Whether the unit is the percentage unit (`%`).
pub fn is_percentage_unit(unit: &Unit) -> bool {
    // Check if the unit's canonical form is "%"
    unit.canonical() == "%"
}

// Helper function to create compound units for division
// Helper function to multiply units with dimensional cancellation
pub fn multiply_units_with_cancellation(left: &Unit, right: &Unit) -> Unit {
    // Extract dimensions from both units
    let (mut num_dims, mut den_dims) = extract_dimensions(left);
    let (right_num, right_den) = extract_dimensions(right);

    // Add right's numerator to our numerator
    for (dim, power) in right_num {
        *num_dims.entry(dim).or_insert(0) += power;
    }

    // Add right's denominator to our denominator
    for (dim, power) in right_den {
        *den_dims.entry(dim).or_insert(0) += power;
    }

    // Cancel out matching dimensions
    let keys: Vec<_> = num_dims.keys().cloned().collect();
    for dim in keys {
        let num_power = num_dims.get(&dim).copied().unwrap_or(0);
        let den_power = den_dims.get(&dim).copied().unwrap_or(0);

        if num_power > 0 && den_power > 0 {
            let cancel = num_power.min(den_power);
            let new_num = num_power - cancel;
            let new_den = den_power - cancel;

            if new_num == 0 {
                num_dims.remove(&dim);
            } else {
                num_dims.insert(dim.clone(), new_num);
            }

            if new_den == 0 {
                den_dims.remove(&dim);
            } else {
                den_dims.insert(dim.clone(), new_den);
            }
        }
    }

    // Remove zero powers
    num_dims.retain(|_, &mut p| p != 0);
    den_dims.retain(|_, &mut p| p != 0);

    // Build result unit, trying to preserve original symbols
    build_unit_from_dimensions_with_originals(num_dims, den_dims, left, right)
}

// Helper function to divide units with dimensional cancellation
pub fn divide_units_with_cancellation(left: &Unit, right: &Unit) -> Unit {
    // Extract dimensions from both units
    let (mut num_dims, mut den_dims) = extract_dimensions(left);
    let (right_num, right_den) = extract_dimensions(right);

    // When dividing, right's numerator goes to our denominator
    for (dim, power) in right_num {
        *den_dims.entry(dim).or_insert(0) += power;
    }

    // And right's denominator goes to our numerator
    for (dim, power) in right_den {
        *num_dims.entry(dim).or_insert(0) += power;
    }

    // Cancel out matching dimensions
    let keys: Vec<_> = num_dims.keys().cloned().collect();
    for dim in keys {
        let num_power = num_dims.get(&dim).copied().unwrap_or(0);
        let den_power = den_dims.get(&dim).copied().unwrap_or(0);

        if num_power > 0 && den_power > 0 {
            let cancel = num_power.min(den_power);
            let new_num = num_power - cancel;
            let new_den = den_power - cancel;

            if new_num == 0 {
                num_dims.remove(&dim);
            } else {
                num_dims.insert(dim.clone(), new_num);
            }

            if new_den == 0 {
                den_dims.remove(&dim);
            } else {
                den_dims.insert(dim.clone(), new_den);
            }
        }
    }

    // Remove zero powers
    num_dims.retain(|_, &mut p| p != 0);
    den_dims.retain(|_, &mut p| p != 0);

    // Build result unit
    build_unit_from_dimensions(num_dims, den_dims)
}

// Build a unit from dimension maps, preserving original symbols when possible
fn build_unit_from_dimensions_with_originals(
    numerator: HashMap<BaseDimension, i32>,
    denominator: HashMap<BaseDimension, i32>,
    left_unit: &Unit,
    right_unit: &Unit,
) -> Unit {
    // If no dimensions, return dimensionless
    if numerator.is_empty() && denominator.is_empty() {
        return Unit::dimensionless();
    }

    // If only one dimension in numerator and no denominator with power 1, try to use original symbol
    if numerator.len() == 1 && denominator.is_empty() {
        let (base, power) = numerator.iter().next().unwrap();
        if *power == 1 {
            // Try to find this dimension in the original units and use their symbol
            if let Some(symbol) = find_original_symbol_for_dimension(base, left_unit, right_unit) {
                return Unit::simple(symbol, base.clone());
            }
            // Fallback to standard symbol
            let symbol = get_standard_symbol(base);
            return Unit::simple(symbol, base.clone());
        }
    }

    // Build compound unit symbol using original symbols where possible
    let symbol = build_unit_symbol_with_originals(&numerator, &denominator, left_unit, right_unit);

    // Convert to Vec format for Dimension::Compound, in a fixed order
    let mut num_vec: Vec<_> = numerator.into_iter().collect();
    let mut den_vec: Vec<_> = denominator.into_iter().collect();
    num_vec.sort();
    den_vec.sort();

    if den_vec.is_empty() && num_vec.len() == 1 {
        // Simple unit (possibly with power)
        let (base, power) = &num_vec[0];
        if *power == 1 {
            if let Some(symbol) = find_original_symbol_for_dimension(base, left_unit, right_unit) {
                Unit::simple(symbol, base.clone())
            } else {
                let symbol = get_standard_symbol(base);
                Unit::simple(symbol, base.clone())
            }
        } else {
            Unit::compound(symbol, num_vec, vec![])
        }
    } else {
        Unit::compound(symbol, num_vec, den_vec)
    }
}

// Find the original symbol for a dimension from the input units
fn find_original_symbol_for_dimension(
    dim: &BaseDimension,
    left: &Unit,
    right: &Unit,
) -> Option<String> {
    // Check if left unit has this dimension as a simple unit
    if let Dimension::Simple(left_dim) = left.dimension() {
        if left_dim == dim {
            return Some(left.canonical().to_string());
        }
    }

    // Check if right unit has this dimension as a simple unit
    if let Dimension::Simple(right_dim) = right.dimension() {
        if right_dim == dim {
            return Some(right.canonical().to_string());
        }
    }

    // Check compound units - extract the symbol for this specific dimension
    if let Dimension::Compound { numerator, .. } = left.dimension() {
        for (d, _) in numerator {
            if d == dim {
                // For compound units like "$/ft", try to extract the currency symbol
                return extract_symbol_from_compound(left.canonical(), dim);
            }
        }
    }

    if let Dimension::Compound { numerator, .. } = right.dimension() {
        for (d, _) in numerator {
            if d == dim {
                return extract_symbol_from_compound(right.canonical(), dim);
            }
        }
    }

    None
}

// Extract symbol for a specific dimension from a compound unit symbol
fn extract_symbol_from_compound(compound: &str, dim: &BaseDimension) -> Option<String> {
    // Parse compound unit to find the symbol for this dimension
    // Handles formats like "mi/hr", "USD/ft", "kg*m", etc.

    // Split by division first
    if let Some(div_pos) = compound.find('/') {
        let numerator_part = &compound[..div_pos];
        let denominator_part = &compound[div_pos + 1..];

        // Check numerator symbols
        if let Some(symbol) = extract_symbol_for_dimension_from_part(numerator_part, dim) {
            return Some(symbol);
        }

        // Check denominator symbols
        if let Some(symbol) = extract_symbol_for_dimension_from_part(denominator_part, dim) {
            return Some(symbol);
        }
    } else {
        // No division, check the whole string
        if let Some(symbol) = extract_symbol_for_dimension_from_part(compound, dim) {
            return Some(symbol);
        }
    }

    None
}

// Extract symbol from a unit part (handles multiplication and powers)
fn extract_symbol_for_dimension_from_part(part: &str, dim: &BaseDimension) -> Option<String> {
    // Split by multiplication
    let symbols: Vec<&str> = part.split('*').collect();

    for symbol in symbols {
        // Remove power notation if present (e.g., "ft^2" -> "ft")
        let base_symbol = if let Some(pow_pos) = symbol.find('^') {
            &symbol[..pow_pos]
        } else {
            symbol
        };

        // Check if this symbol matches the dimension
        if dimension_matches_symbol(dim, base_symbol) {
            return Some(base_symbol.to_string());
        }
    }

    None
}

// Check if a symbol matches a given dimension
fn dimension_matches_symbol(dim: &BaseDimension, symbol: &str) -> bool {
    match dim {
        BaseDimension::Length => {
            matches!(symbol, "m" | "cm" | "mm" | "km" | "in" | "ft" | "yd" | "mi")
        }
        BaseDimension::Mass => matches!(symbol, "g" | "kg" | "mg" | "oz" | "lb"),
        BaseDimension::Time => matches!(
            symbol,
            "s" | "min" | "hr" | "h" | "hour" | "day" | "month" | "year"
        ),
        BaseDimension::Temperature => matches!(symbol, "C" | "F" | "K"),
        BaseDimension::Currency => matches!(symbol, "USD" | "EUR" | "GBP" | "$" | "€" | "£"),
        BaseDimension::DigitalStorage => matches!(
            symbol,
            "B" | "KB" | "MB" | "GB" | "TB" | "PB" | "Kb" | "Mb" | "Gb" | "Tb" | "Pb"
        ),
        BaseDimension::Custom(name) if *dim == BaseDimension::tokens() => {
            symbol == name || symbol == "MTok"
        }
        BaseDimension::Custom(name) => symbol == name,
    }
}

// Build unit symbol with original symbols when possible
fn build_unit_symbol_with_originals(
    numerator: &HashMap<BaseDimension, i32>,
    denominator: &HashMap<BaseDimension, i32>,
    left: &Unit,
    right: &Unit,
) -> String {
    let mut parts = Vec::new();

    // Build numerator
    let mut num_symbols: Vec<_> = numerator
        .iter()
        .map(|(d, p)| {
            let symbol = find_original_symbol_for_dimension(d, left, right)
                .unwrap_or_else(|| get_standard_symbol(d));
            (symbol, p)
        })
        .collect();
    num_symbols.sort();

    for (symbol, power) in num_symbols {
        if *power == 1 {
            parts.push(symbol);
        } else {
            parts.push(format!("{}^{}", symbol, power));
        }
    }

    let num_str = if parts.is_empty() {
        String::new()
    } else {
        parts.join("*")
    };

    // Build denominator
    let mut den_symbols: Vec<_> = denominator
        .iter()
        .map(|(d, p)| {
            let symbol = find_original_symbol_for_dimension(d, left, right)
                .unwrap_or_else(|| get_standard_symbol(d));
            (symbol, p)
        })
        .collect();
    den_symbols.sort();

    let mut den_parts = Vec::new();
    for (symbol, power) in den_symbols {
        if *power == 1 {
            den_parts.push(symbol);
        } else {
            den_parts.push(format!("{}^{}", symbol, power));
        }
    }

    if den_parts.is_empty() {
        num_str
    } else {
        let den_str = den_parts.join("*");
        if num_str.is_empty() {
            format!("1/{}", den_str)
        } else {
            format!("{}/{}", num_str, den_str)
        }
    }
}

// Extract dimensions from a unit into numerator and denominator maps
pub fn extract_dimensions(
    unit: &Unit,
) -> (HashMap<BaseDimension, i32>, HashMap<BaseDimension, i32>) {
    let mut numerator = HashMap::new();
    let mut denominator = HashMap::new();

    match unit.dimension() {
        Dimension::Dimensionless => {}
        Dimension::Simple(base) => {
            numerator.insert(base.clone(), 1);
        }
        Dimension::Compound {
            numerator: num,
            denominator: den,
        } => {
            for (base, power) in num {
                *numerator.entry(base.clone()).or_insert(0) += power;
            }
            for (base, power) in den {
                *denominator.entry(base.clone()).or_insert(0) += power;
            }
        }
    }

    (numerator, denominator)
}

/// Extract unit symbols with their powers from a unit
/// Returns (numerator_symbols, denominator_symbols)
/// where each map contains symbol -> power
///
/// Examples:
/// - "GB" → ({GB: 1}, {})
/// - "GB^2" → ({GB: 2}, {})
/// - "$/GB" → ({$: 1}, {GB: 1})
/// - "GB/Month" → ({GB: 1}, {Month: 1})
/// - "$/GB·Month" → ({$: 1}, {GB: 1, Month: 1})
pub fn extract_unit_symbols(unit: &Unit) -> (HashMap<String, i32>, HashMap<String, i32>) {
    let mut numerator = HashMap::new();
    let mut denominator = HashMap::new();

    let canonical = unit.canonical();

    if canonical.is_empty() {
        return (numerator, denominator);
    }

    // Split by division first
    let parts: Vec<&str> = canonical.split('/').collect();

    if parts.is_empty() {
        return (numerator, denominator);
    }

    // Parse numerator part
    if !parts[0].is_empty() {
        parse_unit_part(parts[0], &mut numerator);
    }

    // Parse denominator part (if exists)
    if parts.len() > 1 {
        // Everything after the first `/` is denominator, as the unit parser
        // reads it: `USD/GB/month` is USD per (GB * month).
        let denom_part = parts[1..].join("*");
        if !denom_part.is_empty() {
            parse_unit_part(&denom_part, &mut denominator);
        }
    }

    (numerator, denominator)
}

/// Parse a unit part (numerator or denominator) and extract symbols with powers
/// Handles multiplication (*) and exponents (^)
fn parse_unit_part(part: &str, map: &mut HashMap<String, i32>) {
    // Split by multiplication
    for term in part.split('*') {
        let term = term.trim();
        if term.is_empty() || term == "1" {
            continue;
        }

        // Check for exponent
        if let Some(caret_pos) = term.find('^') {
            let symbol = term[..caret_pos].trim();
            let power_str = term[caret_pos + 1..].trim();

            if let Ok(power) = power_str.parse::<i32>() {
                *map.entry(symbol.to_string()).or_insert(0) += power;
            } else {
                // Invalid power, treat as power 1
                *map.entry(symbol.to_string()).or_insert(0) += 1;
            }
        } else {
            // No exponent, power is 1
            *map.entry(term.to_string()).or_insert(0) += 1;
        }
    }
}

/// Cancel matching symbols between numerator and denominator with conversion-aware cancellation
/// Returns (final_numerator, final_denominator, conversion_factor)
///
/// Algorithm:
/// 1. Cancel exact symbol matches (e.g., GB/GB → 1)
/// 2. Convert and cancel compatible units (e.g., TB/GB → apply ratio 1024/1)
/// 3. Apply exponents to conversion ratios (e.g., ft^2/m^2 → (ft→m)^2)
pub fn cancel_and_convert_units(
    mut numerator: HashMap<String, i32>,
    mut denominator: HashMap<String, i32>,
    library: &UnitLibrary,
) -> (HashMap<String, i32>, HashMap<String, i32>, f64) {
    let mut conversion_factor = 1.0;

    // Step 1: Cancel exact symbol matches
    let num_keys: Vec<String> = numerator.keys().cloned().collect();
    for symbol in num_keys {
        if let Some(&num_power) = numerator.get(&symbol) {
            if let Some(&den_power) = denominator.get(&symbol) {
                let cancel_power = num_power.min(den_power);
                if cancel_power > 0 {
                    let new_num_power = num_power - cancel_power;
                    let new_den_power = den_power - cancel_power;

                    if new_num_power == 0 {
                        numerator.remove(&symbol);
                    } else {
                        numerator.insert(symbol.clone(), new_num_power);
                    }

                    if new_den_power == 0 {
                        denominator.remove(&symbol);
                    } else {
                        denominator.insert(symbol.clone(), new_den_power);
                    }
                }
            }
        }
    }

    // Step 2: Convert and cancel compatible units
    // Find all pairs of (num_symbol, den_symbol) that are compatible
    let num_symbols: Vec<String> = numerator.keys().cloned().collect();
    let den_symbols: Vec<String> = denominator.keys().cloned().collect();

    for num_symbol in &num_symbols {
        for den_symbol in &den_symbols {
            // Skip if symbols no longer exist (already processed)
            if !numerator.contains_key(num_symbol) || !denominator.contains_key(den_symbol) {
                continue;
            }

            // Check if units are compatible (can be converted)
            if library.can_convert(num_symbol, den_symbol) && num_symbol != den_symbol {
                // Get conversion ratio: exact when the library has a rational
                // path, otherwise the floating-point factor. A conversion with
                // an offset (temperature) is not a ratio, so it never cancels.
                let ratio = library
                    .get_conversion_ratio(num_symbol, den_symbol)
                    .map(|(n, d)| (n as f64, d as f64))
                    .or_else(|| {
                        (library.convert(0.0, num_symbol, den_symbol) == Some(0.0))
                            .then(|| library.convert(1.0, num_symbol, den_symbol))
                            .flatten()
                            .map(|factor| (factor, 1.0))
                    });
                if let Some((ratio_num, ratio_den)) = ratio {
                    let num_power = *numerator.get(num_symbol).unwrap();
                    let den_power = *denominator.get(den_symbol).unwrap();

                    // Cancel as many as possible
                    let cancel_power = num_power.min(den_power);

                    if cancel_power > 0 {
                        // Apply the conversion ratio raised to cancel_power
                        conversion_factor *=
                            ratio_num.powi(cancel_power) / ratio_den.powi(cancel_power);

                        // Update powers
                        let new_num_power = num_power - cancel_power;
                        let new_den_power = den_power - cancel_power;

                        if new_num_power == 0 {
                            numerator.remove(num_symbol);
                        } else {
                            numerator.insert(num_symbol.clone(), new_num_power);
                        }

                        if new_den_power == 0 {
                            denominator.remove(den_symbol);
                        } else {
                            denominator.insert(den_symbol.clone(), new_den_power);
                        }
                    }
                }
            }
        }
    }

    // Remove zero powers
    numerator.retain(|_, &mut p| p != 0);
    denominator.retain(|_, &mut p| p != 0);

    (numerator, denominator, conversion_factor)
}

/// Build a Unit from symbol maps (numerator and denominator with powers)
pub fn build_unit_from_symbols(
    numerator: HashMap<String, i32>,
    denominator: HashMap<String, i32>,
    library: &UnitLibrary,
) -> Unit {
    // If no units, return dimensionless
    if numerator.is_empty() && denominator.is_empty() {
        return Unit::dimensionless();
    }

    // Build symbol string
    let mut num_parts = Vec::new();
    for (symbol, power) in &numerator {
        if *power == 1 {
            num_parts.push(symbol.clone());
        } else {
            num_parts.push(format!("{}^{}", symbol, power));
        }
    }
    num_parts.sort();

    let mut den_parts = Vec::new();
    for (symbol, power) in &denominator {
        if *power == 1 {
            den_parts.push(symbol.clone());
        } else {
            den_parts.push(format!("{}^{}", symbol, power));
        }
    }
    den_parts.sort();

    let canonical_symbol = if den_parts.is_empty() {
        if num_parts.is_empty() {
            String::new()
        } else {
            num_parts.join("*")
        }
    } else {
        let num_str = if num_parts.is_empty() {
            "1".to_string()
        } else {
            num_parts.join("*")
        };
        format!("{}/{}", num_str, den_parts.join("*"))
    };

    // A symbol the library does not define may still have a known dimension
    // (`$` is a currency); anything else is its own custom dimension. No
    // symbol is dropped, so the dimension always matches the unit text.
    let dimension_of = |symbol: &str| {
        super::symbol_dimension(symbol, library)
            .unwrap_or_else(|| BaseDimension::Custom(symbol.to_string()))
    };

    // If single simple unit, return as simple
    if denominator.is_empty() && numerator.len() == 1 {
        let (symbol, power) = numerator.iter().next().unwrap();
        if *power == 1 {
            return match library.get(symbol) {
                Some(unit) => unit.clone(),
                None => Unit::simple(symbol.clone(), dimension_of(symbol)),
            };
        }
    }

    // Build compound unit with dimensions
    let mut num_dims: Vec<(BaseDimension, i32)> = numerator
        .iter()
        .map(|(symbol, power)| (dimension_of(symbol), *power))
        .collect();
    let mut den_dims: Vec<(BaseDimension, i32)> = denominator
        .iter()
        .map(|(symbol, power)| (dimension_of(symbol), *power))
        .collect();

    // HashMap order is random; sort so equal units compare (and serialise)
    // equal every time.
    num_dims.sort();
    den_dims.sort();

    if num_dims.is_empty() && den_dims.is_empty() {
        // Custom or unknown units - return as string unit
        Unit::simple(
            canonical_symbol.clone(),
            BaseDimension::Custom(canonical_symbol),
        )
    } else {
        Unit::compound(canonical_symbol, num_dims, den_dims)
    }
}

/// Transform unit by multiplying all dimension exponents by a factor
/// Used for SQRT (factor=0.5) and POWER (factor=exponent)
pub fn transform_unit_exponents(unit: &Unit, factor: f64) -> Unit {
    // Work on the unit's own symbols when they are all library units, so
    // `(5 ft)^2` is `25 ft^2`. (Rebuilding from dimensions alone would name
    // the result in the standard unit, `25 m^2`, without converting.)
    static LIBRARY: std::sync::OnceLock<UnitLibrary> = std::sync::OnceLock::new();
    transform_unit_exponents_in(unit, factor, LIBRARY.get_or_init(UnitLibrary::new))
}

/// [`transform_unit_exponents`] with an explicit library: a unit whose
/// symbols are all simple library units keeps its symbols (`(5 ft)^2` is
/// `25 ft^2`); otherwise the result is built from the dimensions.
pub fn transform_unit_exponents_in(unit: &Unit, factor: f64, library: &UnitLibrary) -> Unit {
    if let Some(transformed) = transform_unit_symbols(unit, factor, library) {
        return transformed;
    }

    // Extract dimensions
    let (numerator, denominator) = extract_dimensions(unit);

    // Transform all exponents in numerator
    let transformed_numerator: HashMap<BaseDimension, i32> = numerator
        .into_iter()
        .map(|(base, power)| {
            let new_power = ((power as f64) * factor).round() as i32;
            (base, new_power)
        })
        .collect();

    // Transform all exponents in denominator
    let transformed_denominator: HashMap<BaseDimension, i32> = denominator
        .into_iter()
        .map(|(base, power)| {
            let new_power = ((power as f64) * factor).round() as i32;
            (base, new_power)
        })
        .collect();

    // Build the new unit
    build_unit_from_dimensions(transformed_numerator, transformed_denominator)
}

/// Raise every symbol of `unit` to `factor` times its power, keeping the
/// symbols. `None` when a symbol is not a simple library unit or a power
/// would not be a whole number.
fn transform_unit_symbols(unit: &Unit, factor: f64, library: &UnitLibrary) -> Option<Unit> {
    if unit.is_dimensionless() {
        return Some(Unit::dimensionless());
    }

    let (numerator, denominator) = extract_unit_symbols(unit);
    let mut new_numerator = HashMap::new();
    let mut new_denominator = HashMap::new();
    for (symbols, sign) in [(numerator, 1.0), (denominator, -1.0)] {
        for (symbol, power) in symbols {
            library.get(&symbol)?.dimension().as_simple()?;
            let scaled = power as f64 * factor * sign;
            if scaled.fract() != 0.0 {
                return None;
            }
            let scaled = scaled as i32;
            if scaled > 0 {
                *new_numerator.entry(symbol).or_insert(0) += scaled;
            } else if scaled < 0 {
                *new_denominator.entry(symbol).or_insert(0) -= scaled;
            }
        }
    }
    Some(build_unit_from_symbols(
        new_numerator,
        new_denominator,
        library,
    ))
}

// Build a unit from dimension maps
pub fn build_unit_from_dimensions(
    numerator: HashMap<BaseDimension, i32>,
    denominator: HashMap<BaseDimension, i32>,
) -> Unit {
    // If no dimensions, return dimensionless
    if numerator.is_empty() && denominator.is_empty() {
        return Unit::dimensionless();
    }

    // If only one dimension in numerator and no denominator, return simple unit
    if numerator.len() == 1 && denominator.is_empty() {
        let (base, power) = numerator.iter().next().unwrap();
        if *power == 1 {
            // Get the standard symbol for this dimension
            let symbol = get_standard_symbol(base);
            return Unit::simple(symbol, base.clone());
        }
    }

    // Build compound unit symbol
    let symbol = build_unit_symbol(&numerator, &denominator);

    // Convert to Vec format for Dimension::Compound, in a fixed order
    let mut num_vec: Vec<_> = numerator.into_iter().collect();
    let mut den_vec: Vec<_> = denominator.into_iter().collect();
    num_vec.sort();
    den_vec.sort();

    if den_vec.is_empty() && num_vec.len() == 1 {
        // Simple unit (possibly with power)
        let (base, power) = &num_vec[0];
        if *power == 1 {
            let symbol = get_standard_symbol(base);
            Unit::simple(symbol, base.clone())
        } else {
            Unit::compound(symbol, num_vec, vec![])
        }
    } else {
        Unit::compound(symbol, num_vec, den_vec)
    }
}

// Build unit symbol string from dimensions
fn build_unit_symbol(
    numerator: &HashMap<BaseDimension, i32>,
    denominator: &HashMap<BaseDimension, i32>,
) -> String {
    let mut parts = Vec::new();

    // Build numerator
    let mut num_symbols: Vec<_> = numerator
        .iter()
        .map(|(d, p)| (get_standard_symbol(d), p))
        .collect();
    num_symbols.sort();

    for (symbol, power) in num_symbols {
        if *power == 1 {
            parts.push(symbol);
        } else {
            parts.push(format!("{}^{}", symbol, power));
        }
    }

    let num_str = if parts.is_empty() {
        String::new()
    } else {
        parts.join("*")
    };

    // Build denominator
    let mut den_symbols: Vec<_> = denominator
        .iter()
        .map(|(d, p)| (get_standard_symbol(d), p))
        .collect();
    den_symbols.sort();

    let mut den_parts = Vec::new();
    for (symbol, power) in den_symbols {
        if *power == 1 {
            den_parts.push(symbol);
        } else {
            den_parts.push(format!("{}^{}", symbol, power));
        }
    }

    if den_parts.is_empty() {
        num_str
    } else {
        let den_str = den_parts.join("*");
        if num_str.is_empty() {
            format!("1/{}", den_str)
        } else {
            format!("{}/{}", num_str, den_str)
        }
    }
}

// Get standard symbol for a base dimension
fn get_standard_symbol(base: &BaseDimension) -> String {
    match base {
        BaseDimension::Length => "m".to_string(),
        BaseDimension::Mass => "kg".to_string(),
        BaseDimension::Time => "s".to_string(),
        BaseDimension::Currency => "USD".to_string(),
        BaseDimension::Temperature => "C".to_string(),
        BaseDimension::DigitalStorage => "B".to_string(),
        BaseDimension::Custom(name) => name.clone(),
    }
}

/// Convert a value between any two units with the same dimension, symbol by
/// symbol: each symbol is expressed in the standard unit of its dimension
/// (`m`, `kg`, `s`, ...), so `B*cm` converts to `B*m` and `ft*m` to `m^2`.
///
/// Returns `None` when the dimensions differ, a symbol is not a simple
/// library unit, or a conversion has an offset (temperature).
pub fn convert_by_symbols(
    value: f64,
    from: &Unit,
    to: &Unit,
    library: &UnitLibrary,
) -> Option<f64> {
    if !from.is_compatible(to) {
        return None;
    }
    let factor = |unit: &Unit| -> Option<f64> {
        let (numerator, denominator) = extract_unit_symbols(unit);
        let mut factor = 1.0;
        for (symbols, sign) in [(numerator, 1), (denominator, -1)] {
            for (symbol, power) in symbols {
                let base = library.get(&symbol)?.dimension().as_simple()?;
                let standard = get_standard_symbol(base);
                if library.convert(0.0, &symbol, &standard)? != 0.0 {
                    return None;
                }
                factor *= library.convert(1.0, &symbol, &standard)?.powi(sign * power);
            }
        }
        Some(factor)
    };
    Some(value * factor(from)? / factor(to)?)
}

/// Convert a value between two compound units that share a shape
/// (for example `$/quarter` to `$/year`, or `ft^2` to `m^2`).
///
/// Returns `None` when the units are not both `a/b` or both `a^n` forms the
/// library can convert part by part.
pub fn convert_compound_unit(
    value: f64,
    from_unit: &str,
    to_unit: &str,
    library: &UnitLibrary,
) -> Option<f64> {
    // Handle division (e.g., $/quarter -> $/year)
    if let (Some(from_pos), Some(to_pos)) = (from_unit.find('/'), to_unit.find('/')) {
        let from_left = &from_unit[..from_pos];
        let from_right = &from_unit[from_pos + 1..];
        let to_left = &to_unit[..to_pos];
        let to_right = &to_unit[to_pos + 1..];

        // Convert numerator (e.g., $ -> $, both are Currency)
        let factor_left = if from_left == to_left {
            1.0
        } else {
            library.convert(1.0, from_left, to_left)?
        };

        // Convert denominator (e.g., quarter -> year)
        let factor_right = library.convert(1.0, from_right, to_right)?;

        // For division, divide the factors
        // Example: $/quarter -> $/year
        // factor_left = 1.0 ($ -> $)
        // factor_right = 0.25 (quarter -> year, since 1 quarter = 0.25 years)
        // combined_factor = 1.0 / 0.25 = 4.0... wait, that's wrong
        //
        // Actually, let me think about this:
        // 30000 $/quarter means $30000 per quarter
        // To convert to $/year: how many $ per year?
        // If you earn $30000 per quarter, you earn $30000 * 4 per year = $120000/year
        //
        // So the conversion is: value * (quarters per year) = value * 4
        // But factor_right is quarter->year = 0.25 (1 quarter = 0.25 years)
        // So we need: value / factor_right = value / 0.25 = value * 4
        //
        // Let me reconsider:
        // $/quarter -> $/year means ($ / quarter) -> ($ / year)
        // = $ * (1 / quarter) -> $ * (1 / year)
        // = $ * (year / quarter)
        // year/quarter = 1/0.25 = 4
        //
        // So: numerator_factor / denominator_factor
        let combined_factor = factor_left / factor_right;
        return Some(value * combined_factor);
    }

    // Handle power notation (e.g., ft^2 -> m^2)
    if let (Some(from_pos), Some(to_pos)) = (from_unit.find('^'), to_unit.find('^')) {
        let from_base = &from_unit[..from_pos];
        let from_power_str = &from_unit[from_pos + 1..];
        let to_base = &to_unit[..to_pos];
        let to_power_str = &to_unit[to_pos + 1..];

        // Parse the power
        if let (Ok(from_power), Ok(to_power)) =
            (from_power_str.parse::<i32>(), to_power_str.parse::<i32>())
        {
            if from_power == to_power {
                // Get conversion factor for base unit
                if let Some(base_factor) = library.convert(1.0, from_base, to_base) {
                    // Raise to the power
                    let combined_factor = base_factor.powi(from_power);
                    return Some(value * combined_factor);
                }
            }
        }
    }

    None
}
