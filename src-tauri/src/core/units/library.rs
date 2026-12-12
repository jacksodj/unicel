// Built-in unit library with Tier 1 units

use super::{BaseDimension, Unit};
use std::collections::{BTreeMap, HashMap};

/// Conversion factor from one unit to another
/// Stores conversions as rational numbers (numerator/denominator) to preserve precision
#[derive(Debug, Clone)]
pub struct ConversionFactor {
    /// Multiplier to convert from source to target
    pub multiplier: f64,
    /// Offset to apply after multiplying (for temperature)
    pub offset: f64,
    /// Optional rational representation: numerator / denominator
    /// Used for exact integer arithmetic when possible
    pub rational: Option<(i64, i64)>,
}

impl ConversionFactor {
    pub fn new(multiplier: f64) -> Self {
        Self {
            multiplier,
            offset: 0.0,
            rational: None,
        }
    }

    /// Create a conversion factor from a rational number (exact fraction)
    pub fn from_rational(numerator: i64, denominator: i64) -> Self {
        Self {
            multiplier: numerator as f64 / denominator as f64,
            offset: 0.0,
            rational: Some((numerator, denominator)),
        }
    }

    pub fn with_offset(multiplier: f64, offset: f64) -> Self {
        Self {
            multiplier,
            offset,
            rational: None,
        }
    }

    /// Convert a value using this conversion factor
    pub fn convert(&self, value: f64) -> f64 {
        value * self.multiplier + self.offset
    }

    /// Get the rational representation if available
    pub fn as_rational(&self) -> Option<(i64, i64)> {
        self.rational
    }
}

/// Unit library containing all predefined units
#[derive(Debug)]
pub struct UnitLibrary {
    units: HashMap<String, Unit>,
    /// Ordered, so the search for a multi-step conversion visits
    /// neighbours in the same order every run and always finds the same path.
    conversions: BTreeMap<(String, String), ConversionFactor>,
}

impl UnitLibrary {
    /// Create a new unit library with Tier 1 units
    pub fn new() -> Self {
        let mut library = Self {
            units: HashMap::new(),
            conversions: BTreeMap::new(),
        };

        library.add_length_units();
        library.add_mass_units();
        library.add_time_units();
        library.add_temperature_units();
        library.add_currency_units();
        library.add_digital_storage_units();

        library
    }

    /// Add a unit to the library
    fn add_unit(&mut self, symbol: &str, unit: Unit) {
        self.units.insert(symbol.to_string(), unit);
    }

    /// Add a conversion factor between two units
    fn add_conversion(&mut self, from: &str, to: &str, factor: ConversionFactor) {
        self.conversions
            .insert((from.to_string(), to.to_string()), factor);
    }

    /// Get a unit by its symbol
    pub fn get(&self, symbol: &str) -> Option<&Unit> {
        self.units.get(symbol)
    }

    /// Get a conversion factor between two units
    pub fn get_conversion(&self, from: &str, to: &str) -> Option<&ConversionFactor> {
        self.conversions.get(&(from.to_string(), to.to_string()))
    }

    /// Check if a unit symbol exists
    pub fn contains(&self, symbol: &str) -> bool {
        self.units.contains_key(symbol)
    }

    /// Every symbol the library defines, in sorted order.
    pub fn symbols(&self) -> impl Iterator<Item = &str> {
        let mut symbols: Vec<&str> = self.units.keys().map(String::as_str).collect();
        symbols.sort_unstable();
        symbols.into_iter()
    }

    /// Convert a value from one library symbol to another through the
    /// table (the single-symbol primitive). Code outside `core::units`
    /// converts through [`super::Converter`], which builds compound units,
    /// currency rates and currency signs on top of this.
    /// Returns None if units are not compatible or conversion doesn't exist
    /// Uses BFS to find multi-hop conversion paths if no direct conversion exists
    pub fn convert(&self, value: f64, from: &str, to: &str) -> Option<f64> {
        // If same unit, no conversion needed
        if from == to {
            return Some(value);
        }

        // Check if both units exist
        let from_unit = self.get(from)?;
        let to_unit = self.get(to)?;

        // Check if units are compatible
        if !from_unit.is_compatible(to_unit) {
            return None;
        }

        // Try direct conversion first
        if let Some(factor) = self.get_conversion(from, to) {
            return Some(factor.convert(value));
        }

        // If no direct conversion, use BFS to find a path
        self.convert_via_path(value, from, to)
    }

    /// Find and apply a multi-hop conversion path using BFS
    /// Optimizes order of operations to preserve precision by grouping multiplications and divisions
    fn convert_via_path(&self, value: f64, from: &str, to: &str) -> Option<f64> {
        use std::collections::{HashSet, VecDeque};

        // BFS to find shortest conversion path
        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();
        let mut parent: HashMap<String, String> = HashMap::new();

        queue.push_back(from.to_string());
        visited.insert(from.to_string());

        // BFS to find path
        while let Some(current) = queue.pop_front() {
            if current == to {
                // Found path! Reconstruct it
                let mut path: Vec<(String, String)> = Vec::new();
                let mut node = to.to_string();

                while let Some(prev) = parent.get(&node) {
                    path.push((prev.clone(), node.clone()));
                    node = prev.clone();
                }

                path.reverse();

                // Check if all factors have rational representations (for exact arithmetic)
                let mut all_rational = true;
                let mut has_offset = false;
                let mut rational_numerators = Vec::new();
                let mut rational_denominators = Vec::new();

                for (from_unit, to_unit) in &path {
                    {
                        let factor = self.get_conversion(from_unit, to_unit)?;
                        // Check for offset (temperature conversions)
                        if factor.offset != 0.0 {
                            has_offset = true;
                        }

                        // Check if this factor has a rational representation
                        if let Some((num, denom)) = factor.as_rational() {
                            rational_numerators.push(num);
                            rational_denominators.push(denom);
                        } else {
                            all_rational = false;
                        }
                    }
                }

                // If any conversion has an offset (temperature), fall back to sequential application
                // because offsets don't commute with multiplication/division
                if has_offset {
                    let mut result = value;
                    for (from_unit, to_unit) in path {
                        {
                            let factor = self.get_conversion(&from_unit, &to_unit)?;
                            result = factor.convert(result);
                        }
                    }
                    return Some(result);
                }

                // If all factors are rational, use exact rational arithmetic
                if all_rational {
                    // Compute total factor as: (n1 × n2 × ...) / (d1 × d2 × ...)
                    let total_numerator: i64 = rational_numerators.iter().product();
                    let total_denominator: i64 = rational_denominators.iter().product();

                    // Apply conversion: value × (total_numerator / total_denominator)
                    // Do multiplication first, then division to preserve precision
                    let result = (value * total_numerator as f64) / total_denominator as f64;
                    return Some(result);
                }

                // Fall back to floating-point arithmetic
                let mut result = value;
                for (from_unit, to_unit) in path {
                    {
                        let factor = self.get_conversion(&from_unit, &to_unit)?;
                        result = factor.convert(result);
                    }
                }

                return Some(result);
            }

            // Explore neighbors (all units that current can convert to)
            // Prioritize rational conversions to maintain precision
            let mut rational_neighbors = Vec::new();
            let mut other_neighbors = Vec::new();

            for ((conv_from, conv_to), factor) in &self.conversions {
                if conv_from == &current && !visited.contains(conv_to) {
                    if factor.as_rational().is_some() {
                        rational_neighbors.push(conv_to.clone());
                    } else {
                        other_neighbors.push(conv_to.clone());
                    }
                }
            }

            // Add rational neighbors first (they'll be explored first in BFS)
            for neighbor in rational_neighbors.iter().chain(other_neighbors.iter()) {
                visited.insert(neighbor.clone());
                parent.insert(neighbor.clone(), current.clone());
                queue.push_back(neighbor.clone());
            }
        }

        None // No path found
    }

    /// Check if two units are compatible (can be converted)
    pub fn can_convert(&self, from: &str, to: &str) -> bool {
        if from == to {
            return true;
        }

        if let (Some(from_unit), Some(to_unit)) = (self.get(from), self.get(to)) {
            from_unit.is_compatible(to_unit)
        } else {
            false
        }
    }

    /// Get conversion ratio between two units as a rational number (numerator, denominator)
    /// Uses BFS pathfinding and accumulates rational factors for exact arithmetic
    /// Returns None if units are incompatible or conversion path doesn't exist
    pub fn get_conversion_ratio(&self, from: &str, to: &str) -> Option<(i64, i64)> {
        use std::collections::{HashSet, VecDeque};

        // Same unit = identity ratio
        if from == to {
            return Some((1, 1));
        }

        // Check if both units exist and are compatible
        let from_unit = self.get(from)?;
        let to_unit = self.get(to)?;
        if !from_unit.is_compatible(to_unit) {
            return None;
        }

        // Try direct conversion first
        if let Some(factor) = self.get_conversion(from, to) {
            return factor.as_rational();
        }

        // Use BFS to find shortest conversion path
        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();
        let mut parent: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();

        queue.push_back(from.to_string());
        visited.insert(from.to_string());

        // BFS to find path
        while let Some(current) = queue.pop_front() {
            if current == to {
                // Found path! Reconstruct it
                let mut path: Vec<(String, String)> = Vec::new();
                let mut node = to.to_string();

                while let Some(prev) = parent.get(&node) {
                    path.push((prev.clone(), node.clone()));
                    node = prev.clone();
                }

                path.reverse();

                // Check if all factors have rational representations
                let mut all_rational = true;
                let mut has_offset = false;
                let mut rational_numerators = Vec::new();
                let mut rational_denominators = Vec::new();

                for (from_unit, to_unit) in &path {
                    {
                        let factor = self.get_conversion(from_unit, to_unit)?;
                        if factor.offset != 0.0 {
                            has_offset = true;
                        }

                        if let Some((num, denom)) = factor.as_rational() {
                            rational_numerators.push(num);
                            rational_denominators.push(denom);
                        } else {
                            all_rational = false;
                        }
                    }
                }

                // Cannot express conversions with offsets as simple ratios
                if has_offset {
                    return None;
                }

                // If all factors are rational, compute combined ratio
                if all_rational {
                    let total_numerator: i64 = rational_numerators.iter().product();
                    let total_denominator: i64 = rational_denominators.iter().product();
                    return Some((total_numerator, total_denominator));
                }

                return None;
            }

            // Explore neighbors
            for (conv_from, conv_to) in self.conversions.keys() {
                if conv_from == &current && !visited.contains(conv_to) {
                    visited.insert(conv_to.clone());
                    parent.insert(conv_to.clone(), current.clone());
                    queue.push_back(conv_to.clone());
                }
            }
        }

        None // No path found
    }

    /// Determine which of two compatible units is "finer" (smaller scale)
    /// Returns the unit that produces a smaller value when converting 1 unit to a common base
    /// Example: get_finer_unit("min", "sec") returns "sec" (1 min = 60 sec, so sec is finer)
    pub fn get_finer_unit<'a>(&self, unit_a: &'a str, unit_b: &'a str) -> Option<&'a str> {
        // If same unit, neither is finer
        if unit_a == unit_b {
            return Some(unit_a);
        }

        // Check if both units exist and are compatible
        let unit_a_obj = self.get(unit_a)?;
        let unit_b_obj = self.get(unit_b)?;
        if !unit_a_obj.is_compatible(unit_b_obj) {
            return None;
        }

        // Convert 1 unit of A to B
        let a_to_b = self.convert(1.0, unit_a, unit_b)?;

        // If a_to_b > 1, then B is finer (1 A = many B)
        // If a_to_b <= 1, then A is finer (or equal scale)
        if a_to_b > 1.0 {
            Some(unit_b)
        } else {
            Some(unit_a)
        }
    }

    // === Length Units ===
    fn add_length_units(&mut self) {
        // Metric - short forms
        self.add_unit("m", Unit::simple("m", BaseDimension::Length));
        self.add_unit("cm", Unit::simple("cm", BaseDimension::Length));
        self.add_unit("mm", Unit::simple("mm", BaseDimension::Length));
        self.add_unit("km", Unit::simple("km", BaseDimension::Length));

        // Metric - long forms (singular and plural)
        self.add_unit("meter", Unit::simple("meter", BaseDimension::Length));
        self.add_unit("meters", Unit::simple("meters", BaseDimension::Length));
        self.add_unit(
            "centimeter",
            Unit::simple("centimeter", BaseDimension::Length),
        );
        self.add_unit(
            "centimeters",
            Unit::simple("centimeters", BaseDimension::Length),
        );
        self.add_unit(
            "millimeter",
            Unit::simple("millimeter", BaseDimension::Length),
        );
        self.add_unit(
            "millimeters",
            Unit::simple("millimeters", BaseDimension::Length),
        );
        self.add_unit(
            "kilometer",
            Unit::simple("kilometer", BaseDimension::Length),
        );
        self.add_unit(
            "kilometers",
            Unit::simple("kilometers", BaseDimension::Length),
        );

        // Imperial - short forms
        self.add_unit("in", Unit::simple("in", BaseDimension::Length));
        self.add_unit("ft", Unit::simple("ft", BaseDimension::Length));
        self.add_unit("yd", Unit::simple("yd", BaseDimension::Length));
        self.add_unit("mi", Unit::simple("mi", BaseDimension::Length));

        // Imperial - long forms (singular and plural)
        self.add_unit("inch", Unit::simple("inch", BaseDimension::Length));
        self.add_unit("inches", Unit::simple("inches", BaseDimension::Length));
        self.add_unit("foot", Unit::simple("foot", BaseDimension::Length));
        self.add_unit("feet", Unit::simple("feet", BaseDimension::Length));
        self.add_unit("yard", Unit::simple("yard", BaseDimension::Length));
        self.add_unit("yards", Unit::simple("yards", BaseDimension::Length));
        self.add_unit("mile", Unit::simple("mile", BaseDimension::Length));
        self.add_unit("miles", Unit::simple("miles", BaseDimension::Length));

        // Conversions (all to meters as base)
        // Metric - short to short
        self.add_conversion("cm", "m", ConversionFactor::new(0.01));
        self.add_conversion("m", "cm", ConversionFactor::new(100.0));
        self.add_conversion("mm", "m", ConversionFactor::new(0.001));
        self.add_conversion("m", "mm", ConversionFactor::new(1000.0));
        self.add_conversion("km", "m", ConversionFactor::new(1000.0));
        self.add_conversion("m", "km", ConversionFactor::new(0.001));

        // Metric - long to short (canonical)
        self.add_conversion("meter", "m", ConversionFactor::new(1.0));
        self.add_conversion("meters", "m", ConversionFactor::new(1.0));
        self.add_conversion("centimeter", "cm", ConversionFactor::new(1.0));
        self.add_conversion("centimeters", "cm", ConversionFactor::new(1.0));
        self.add_conversion("millimeter", "mm", ConversionFactor::new(1.0));
        self.add_conversion("millimeters", "mm", ConversionFactor::new(1.0));
        self.add_conversion("kilometer", "km", ConversionFactor::new(1.0));
        self.add_conversion("kilometers", "km", ConversionFactor::new(1.0));

        // Imperial - short to short
        // The imperial units are defined exactly in metric terms (1 in =
        // 25.4 mm, 1 lb = 0.45359237 kg), so the factors are exact fractions
        // and each direction is the exact inverse of the other.
        self.add_conversion("in", "m", ConversionFactor::from_rational(127, 5000));
        self.add_conversion("m", "in", ConversionFactor::from_rational(5000, 127));
        self.add_conversion("ft", "m", ConversionFactor::from_rational(381, 1250));
        self.add_conversion("m", "ft", ConversionFactor::from_rational(1250, 381));
        self.add_conversion("yd", "m", ConversionFactor::from_rational(1143, 1250));
        self.add_conversion("m", "yd", ConversionFactor::from_rational(1250, 1143));
        self.add_conversion("mi", "m", ConversionFactor::from_rational(201_168, 125));
        self.add_conversion("m", "mi", ConversionFactor::from_rational(125, 201_168));

        // Imperial - long to short (canonical)
        self.add_conversion("inch", "in", ConversionFactor::new(1.0));
        self.add_conversion("inches", "in", ConversionFactor::new(1.0));
        self.add_conversion("foot", "ft", ConversionFactor::new(1.0));
        self.add_conversion("feet", "ft", ConversionFactor::new(1.0));
        self.add_conversion("yard", "yd", ConversionFactor::new(1.0));
        self.add_conversion("yards", "yd", ConversionFactor::new(1.0));
        self.add_conversion("mile", "mi", ConversionFactor::new(1.0));
        self.add_conversion("miles", "mi", ConversionFactor::new(1.0));

        // Imperial to Imperial (using rational numbers for exact arithmetic)
        self.add_conversion("ft", "in", ConversionFactor::from_rational(12, 1));
        self.add_conversion("in", "ft", ConversionFactor::from_rational(1, 12));
        self.add_conversion("yd", "ft", ConversionFactor::from_rational(3, 1));
        self.add_conversion("ft", "yd", ConversionFactor::from_rational(1, 3));
        self.add_conversion("mi", "ft", ConversionFactor::from_rational(5280, 1));
        self.add_conversion("ft", "mi", ConversionFactor::from_rational(1, 5280));
        // Note: mi ↔ yd conversions handled via multi-hop path (mi → ft → yd)
        // Using rational arithmetic: (value × 5280/1 × 1/3) = (value × 5280) / 3 = exact result
    }

    // === Mass Units ===
    fn add_mass_units(&mut self) {
        // Metric - short forms
        self.add_unit("g", Unit::simple("g", BaseDimension::Mass));
        self.add_unit("kg", Unit::simple("kg", BaseDimension::Mass));
        self.add_unit("mg", Unit::simple("mg", BaseDimension::Mass));

        // Metric - long forms
        self.add_unit("gram", Unit::simple("gram", BaseDimension::Mass));
        self.add_unit("grams", Unit::simple("grams", BaseDimension::Mass));
        self.add_unit("kilogram", Unit::simple("kilogram", BaseDimension::Mass));
        self.add_unit("kilograms", Unit::simple("kilograms", BaseDimension::Mass));
        self.add_unit("milligram", Unit::simple("milligram", BaseDimension::Mass));
        self.add_unit(
            "milligrams",
            Unit::simple("milligrams", BaseDimension::Mass),
        );

        // Imperial - short forms
        self.add_unit("oz", Unit::simple("oz", BaseDimension::Mass));
        self.add_unit("lb", Unit::simple("lb", BaseDimension::Mass));

        // Imperial - long forms
        self.add_unit("ounce", Unit::simple("ounce", BaseDimension::Mass));
        self.add_unit("ounces", Unit::simple("ounces", BaseDimension::Mass));
        self.add_unit("pound", Unit::simple("pound", BaseDimension::Mass));
        self.add_unit("pounds", Unit::simple("pounds", BaseDimension::Mass));

        // Conversions (all to kg as base)
        // Metric - short to short
        self.add_conversion("g", "kg", ConversionFactor::new(0.001));
        self.add_conversion("kg", "g", ConversionFactor::new(1000.0));
        self.add_conversion("mg", "kg", ConversionFactor::new(0.000001));
        self.add_conversion("kg", "mg", ConversionFactor::new(1_000_000.0));

        // Metric - long to short
        self.add_conversion("gram", "g", ConversionFactor::new(1.0));
        self.add_conversion("grams", "g", ConversionFactor::new(1.0));
        self.add_conversion("kilogram", "kg", ConversionFactor::new(1.0));
        self.add_conversion("kilograms", "kg", ConversionFactor::new(1.0));
        self.add_conversion("milligram", "mg", ConversionFactor::new(1.0));
        self.add_conversion("milligrams", "mg", ConversionFactor::new(1.0));

        // Imperial - short to short
        self.add_conversion(
            "oz",
            "kg",
            ConversionFactor::from_rational(45_359_237, 1_600_000_000),
        );
        self.add_conversion(
            "kg",
            "oz",
            ConversionFactor::from_rational(1_600_000_000, 45_359_237),
        );
        self.add_conversion(
            "lb",
            "kg",
            ConversionFactor::from_rational(45_359_237, 100_000_000),
        );
        self.add_conversion(
            "kg",
            "lb",
            ConversionFactor::from_rational(100_000_000, 45_359_237),
        );

        // Imperial - long to short
        self.add_conversion("ounce", "oz", ConversionFactor::new(1.0));
        self.add_conversion("ounces", "oz", ConversionFactor::new(1.0));
        self.add_conversion("pound", "lb", ConversionFactor::new(1.0));
        self.add_conversion("pounds", "lb", ConversionFactor::new(1.0));

        // Imperial to Imperial
        self.add_conversion("lb", "oz", ConversionFactor::new(16.0));
        self.add_conversion("oz", "lb", ConversionFactor::from_rational(1, 16));
    }

    // === Time Units ===
    fn add_time_units(&mut self) {
        // Short forms
        self.add_unit("s", Unit::simple("s", BaseDimension::Time));
        self.add_unit("min", Unit::simple("min", BaseDimension::Time));
        self.add_unit("hr", Unit::simple("hr", BaseDimension::Time));
        self.add_unit("h", Unit::simple("h", BaseDimension::Time)); // alias for hr
        self.add_unit("day", Unit::simple("day", BaseDimension::Time));
        self.add_unit("month", Unit::simple("month", BaseDimension::Time));
        self.add_unit("quarter", Unit::simple("quarter", BaseDimension::Time));
        self.add_unit("year", Unit::simple("year", BaseDimension::Time));
        self.add_unit("yr", Unit::simple("yr", BaseDimension::Time)); // alias for year

        // Long forms
        self.add_unit("second", Unit::simple("second", BaseDimension::Time));
        self.add_unit("seconds", Unit::simple("seconds", BaseDimension::Time));
        self.add_unit("minute", Unit::simple("minute", BaseDimension::Time));
        self.add_unit("minutes", Unit::simple("minutes", BaseDimension::Time));
        self.add_unit("hour", Unit::simple("hour", BaseDimension::Time));
        self.add_unit("hours", Unit::simple("hours", BaseDimension::Time));
        self.add_unit("days", Unit::simple("days", BaseDimension::Time));
        self.add_unit("months", Unit::simple("months", BaseDimension::Time));
        self.add_unit("quarters", Unit::simple("quarters", BaseDimension::Time));
        self.add_unit("years", Unit::simple("years", BaseDimension::Time));

        // Conversions (all to seconds as base) - short to short
        self.add_conversion("min", "s", ConversionFactor::new(60.0));
        self.add_conversion("s", "min", ConversionFactor::new(1.0 / 60.0));
        self.add_conversion("hr", "s", ConversionFactor::new(3600.0));
        self.add_conversion("s", "hr", ConversionFactor::new(1.0 / 3600.0));
        self.add_conversion("h", "s", ConversionFactor::new(3600.0));
        self.add_conversion("s", "h", ConversionFactor::new(1.0 / 3600.0));
        self.add_conversion("day", "s", ConversionFactor::new(86400.0));
        self.add_conversion("s", "day", ConversionFactor::new(1.0 / 86400.0));
        self.add_conversion("month", "s", ConversionFactor::new(2_628_000.0)); // 365/12 days
        self.add_conversion("s", "month", ConversionFactor::new(1.0 / 2_628_000.0));
        self.add_conversion("year", "s", ConversionFactor::new(31_536_000.0)); // 365 days
        self.add_conversion("s", "year", ConversionFactor::new(1.0 / 31_536_000.0));
        self.add_conversion("yr", "s", ConversionFactor::new(31_536_000.0)); // alias for year
        self.add_conversion("s", "yr", ConversionFactor::new(1.0 / 31_536_000.0));

        // Long to short conversions
        self.add_conversion("second", "s", ConversionFactor::new(1.0));
        self.add_conversion("seconds", "s", ConversionFactor::new(1.0));
        self.add_conversion("minute", "min", ConversionFactor::new(1.0));
        self.add_conversion("minutes", "min", ConversionFactor::new(1.0));
        self.add_conversion("hour", "hr", ConversionFactor::new(1.0));
        self.add_conversion("hours", "hr", ConversionFactor::new(1.0));
        self.add_conversion("days", "day", ConversionFactor::new(1.0));
        self.add_conversion("months", "month", ConversionFactor::new(1.0));
        self.add_conversion("quarters", "quarter", ConversionFactor::new(1.0));
        self.add_conversion("years", "year", ConversionFactor::new(1.0));

        // Time to Time - short to short
        self.add_conversion("hr", "min", ConversionFactor::new(60.0));
        self.add_conversion("min", "hr", ConversionFactor::new(1.0 / 60.0));
        self.add_conversion("day", "hr", ConversionFactor::new(24.0));
        self.add_conversion("hr", "day", ConversionFactor::new(1.0 / 24.0));
        // A month is a twelfth of the 365-day year everywhere in this table
        // (it used to be 30.42 days here but 2,628,000 s above, so the
        // answer depended on which conversion path was taken).
        self.add_conversion("month", "day", ConversionFactor::new(365.0 / 12.0));
        self.add_conversion("day", "month", ConversionFactor::new(12.0 / 365.0));
        self.add_conversion("month", "hr", ConversionFactor::new(730.0)); // 365/12 * 24
        self.add_conversion("hr", "month", ConversionFactor::new(1.0 / 730.0));

        // Quarter conversions (1 quarter = 3 months)
        self.add_conversion("quarter", "month", ConversionFactor::new(3.0));
        self.add_conversion("month", "quarter", ConversionFactor::new(1.0 / 3.0));
        self.add_conversion("quarter", "day", ConversionFactor::new(365.0 / 4.0));
        self.add_conversion("day", "quarter", ConversionFactor::new(4.0 / 365.0));

        self.add_conversion("year", "day", ConversionFactor::new(365.0));
        self.add_conversion("day", "year", ConversionFactor::new(1.0 / 365.0));
        self.add_conversion("year", "month", ConversionFactor::new(12.0));
        self.add_conversion("month", "year", ConversionFactor::new(1.0 / 12.0));
        self.add_conversion("year", "quarter", ConversionFactor::new(4.0));
        self.add_conversion("quarter", "year", ConversionFactor::new(1.0 / 4.0));

        // Year alias (yr) conversions
        self.add_conversion("yr", "year", ConversionFactor::new(1.0));
        self.add_conversion("year", "yr", ConversionFactor::new(1.0));
        self.add_conversion("yr", "quarter", ConversionFactor::new(4.0));
        self.add_conversion("quarter", "yr", ConversionFactor::new(1.0 / 4.0));
        self.add_conversion("yr", "month", ConversionFactor::new(12.0));
        self.add_conversion("month", "yr", ConversionFactor::new(1.0 / 12.0));
        self.add_conversion("yr", "day", ConversionFactor::new(365.0));
        self.add_conversion("day", "yr", ConversionFactor::new(1.0 / 365.0));
    }

    // === Temperature Units ===
    fn add_temperature_units(&mut self) {
        // Short forms
        self.add_unit("C", Unit::simple("C", BaseDimension::Temperature));
        self.add_unit("F", Unit::simple("F", BaseDimension::Temperature));
        self.add_unit("K", Unit::simple("K", BaseDimension::Temperature));

        // Long forms
        self.add_unit(
            "Celsius",
            Unit::simple("Celsius", BaseDimension::Temperature),
        );
        self.add_unit(
            "celsius",
            Unit::simple("celsius", BaseDimension::Temperature),
        );
        self.add_unit(
            "Fahrenheit",
            Unit::simple("Fahrenheit", BaseDimension::Temperature),
        );
        self.add_unit(
            "fahrenheit",
            Unit::simple("fahrenheit", BaseDimension::Temperature),
        );
        self.add_unit("Kelvin", Unit::simple("Kelvin", BaseDimension::Temperature));
        self.add_unit("kelvin", Unit::simple("kelvin", BaseDimension::Temperature));

        // Temperature conversions (using formulas)
        // C to F: (C × 9/5) + 32
        // F to C: (F − 32) × 5/9
        // C to K: C + 273.15
        // K to C: K − 273.15

        // Short form conversions
        self.add_conversion("C", "F", ConversionFactor::with_offset(1.8, 32.0));
        self.add_conversion(
            "F",
            "C",
            ConversionFactor::with_offset(5.0 / 9.0, -160.0 / 9.0),
        );
        self.add_conversion("C", "K", ConversionFactor::with_offset(1.0, 273.15));
        self.add_conversion("K", "C", ConversionFactor::with_offset(1.0, -273.15));
        self.add_conversion(
            "F",
            "K",
            ConversionFactor::with_offset(5.0 / 9.0, 273.15 - 32.0 * 5.0 / 9.0),
        );
        self.add_conversion("K", "F", ConversionFactor::with_offset(1.8, -459.67));

        // Long to short conversions (identity - no offset needed)
        self.add_conversion("Celsius", "C", ConversionFactor::new(1.0));
        self.add_conversion("celsius", "C", ConversionFactor::new(1.0));
        self.add_conversion("Fahrenheit", "F", ConversionFactor::new(1.0));
        self.add_conversion("fahrenheit", "F", ConversionFactor::new(1.0));
        self.add_conversion("Kelvin", "K", ConversionFactor::new(1.0));
        self.add_conversion("kelvin", "K", ConversionFactor::new(1.0));
    }

    // === Currency Units ===
    fn add_currency_units(&mut self) {
        self.add_unit("USD", Unit::simple("USD", BaseDimension::Currency));
        self.add_unit("EUR", Unit::simple("EUR", BaseDimension::Currency));
        self.add_unit("GBP", Unit::simple("GBP", BaseDimension::Currency));

        // Note: Currency conversions are hardcoded for MLP
        // In the full version, these would come from MCP servers
        self.add_conversion("EUR", "USD", ConversionFactor::new(1.08)); // 1 EUR = 1.08 USD
        self.add_conversion("USD", "EUR", ConversionFactor::new(1.0 / 1.08));
        self.add_conversion("GBP", "USD", ConversionFactor::new(1.27)); // 1 GBP = 1.27 USD
        self.add_conversion("USD", "GBP", ConversionFactor::new(1.0 / 1.27));
        // Cross rate derived from the two USD rates, so GBP -> EUR agrees
        // with GBP -> USD -> EUR (it was 1.18, 0.35% off).
        self.add_conversion("GBP", "EUR", ConversionFactor::new(1.27 / 1.08)); // ~1.176 EUR
        self.add_conversion("EUR", "GBP", ConversionFactor::new(1.08 / 1.27));
    }

    // === Digital Storage Units ===
    fn add_digital_storage_units(&mut self) {
        // Bytes (base 1024)
        self.add_unit("B", Unit::simple("B", BaseDimension::DigitalStorage));
        self.add_unit("KB", Unit::simple("KB", BaseDimension::DigitalStorage));
        self.add_unit("MB", Unit::simple("MB", BaseDimension::DigitalStorage));
        self.add_unit("GB", Unit::simple("GB", BaseDimension::DigitalStorage));
        self.add_unit("TB", Unit::simple("TB", BaseDimension::DigitalStorage));
        self.add_unit("PB", Unit::simple("PB", BaseDimension::DigitalStorage));

        // Bits (lowercase b, base 1000)
        self.add_unit("b", Unit::simple("b", BaseDimension::DigitalStorage));
        self.add_unit("Kb", Unit::simple("Kb", BaseDimension::DigitalStorage));
        self.add_unit("Mb", Unit::simple("Mb", BaseDimension::DigitalStorage));
        self.add_unit("Gb", Unit::simple("Gb", BaseDimension::DigitalStorage));
        self.add_unit("Tb", Unit::simple("Tb", BaseDimension::DigitalStorage));
        self.add_unit("Pb", Unit::simple("Pb", BaseDimension::DigitalStorage));

        // Tokens (for LLMs)
        self.add_unit("Tok", Unit::simple("Tok", BaseDimension::tokens()));
        self.add_unit("MTok", Unit::simple("MTok", BaseDimension::tokens()));

        // Byte conversions (using powers of 1024 with rational numbers for exact arithmetic)
        self.add_conversion("KB", "B", ConversionFactor::from_rational(1024, 1));
        self.add_conversion("B", "KB", ConversionFactor::from_rational(1, 1024));
        self.add_conversion("MB", "KB", ConversionFactor::from_rational(1024, 1));
        self.add_conversion("KB", "MB", ConversionFactor::from_rational(1, 1024));
        self.add_conversion("MB", "B", ConversionFactor::from_rational(1024 * 1024, 1));
        self.add_conversion("B", "MB", ConversionFactor::from_rational(1, 1024 * 1024));
        self.add_conversion("GB", "MB", ConversionFactor::from_rational(1024, 1));
        self.add_conversion("MB", "GB", ConversionFactor::from_rational(1, 1024));
        self.add_conversion("GB", "KB", ConversionFactor::from_rational(1024 * 1024, 1));
        self.add_conversion("KB", "GB", ConversionFactor::from_rational(1, 1024 * 1024));
        self.add_conversion(
            "GB",
            "B",
            ConversionFactor::from_rational(1024 * 1024 * 1024, 1),
        );
        self.add_conversion(
            "B",
            "GB",
            ConversionFactor::from_rational(1, 1024 * 1024 * 1024),
        );
        self.add_conversion("TB", "GB", ConversionFactor::from_rational(1024, 1));
        self.add_conversion("GB", "TB", ConversionFactor::from_rational(1, 1024));
        self.add_conversion("TB", "MB", ConversionFactor::from_rational(1024 * 1024, 1));
        self.add_conversion("MB", "TB", ConversionFactor::from_rational(1, 1024 * 1024));
        self.add_conversion(
            "TB",
            "B",
            ConversionFactor::from_rational(1024 * 1024 * 1024 * 1024, 1),
        );
        self.add_conversion(
            "B",
            "TB",
            ConversionFactor::from_rational(1, 1024 * 1024 * 1024 * 1024),
        );
        self.add_conversion("PB", "TB", ConversionFactor::from_rational(1024, 1));
        self.add_conversion("TB", "PB", ConversionFactor::from_rational(1, 1024));

        // Bit conversions (using powers of 1000)
        self.add_conversion("Kb", "b", ConversionFactor::new(1000.0));
        self.add_conversion("b", "Kb", ConversionFactor::new(1.0 / 1000.0));
        self.add_conversion("Mb", "Kb", ConversionFactor::new(1000.0));
        self.add_conversion("Kb", "Mb", ConversionFactor::new(1.0 / 1000.0));
        self.add_conversion("Mb", "b", ConversionFactor::new(1_000_000.0));
        self.add_conversion("b", "Mb", ConversionFactor::new(1.0 / 1_000_000.0));
        self.add_conversion("Gb", "Mb", ConversionFactor::new(1000.0));
        self.add_conversion("Mb", "Gb", ConversionFactor::new(1.0 / 1000.0));
        self.add_conversion("Gb", "Kb", ConversionFactor::new(1_000_000.0));
        self.add_conversion("Kb", "Gb", ConversionFactor::new(1.0 / 1_000_000.0));
        self.add_conversion("Gb", "b", ConversionFactor::new(1_000_000_000.0));
        self.add_conversion("b", "Gb", ConversionFactor::new(1.0 / 1_000_000_000.0));
        self.add_conversion("Tb", "Gb", ConversionFactor::new(1000.0));
        self.add_conversion("Gb", "Tb", ConversionFactor::new(1.0 / 1000.0));
        self.add_conversion("Tb", "Mb", ConversionFactor::new(1_000_000.0));
        self.add_conversion("Mb", "Tb", ConversionFactor::new(1.0 / 1_000_000.0));
        self.add_conversion("Tb", "b", ConversionFactor::new(1_000_000_000_000.0));
        self.add_conversion("b", "Tb", ConversionFactor::new(1.0 / 1_000_000_000_000.0));
        self.add_conversion("Pb", "Tb", ConversionFactor::new(1000.0));
        self.add_conversion("Tb", "Pb", ConversionFactor::new(1.0 / 1000.0));

        // Bits to Bytes conversions (1 byte = 8 bits)
        self.add_conversion("B", "b", ConversionFactor::new(8.0));
        self.add_conversion("b", "B", ConversionFactor::new(1.0 / 8.0));
        self.add_conversion("KB", "Kb", ConversionFactor::new(8.192)); // 1024 bytes * 8 / 1000
        self.add_conversion("Kb", "KB", ConversionFactor::new(1.0 / 8.192));
        self.add_conversion("MB", "Mb", ConversionFactor::new(8.388608)); // 1024^2 * 8 / 1000^2
        self.add_conversion("Mb", "MB", ConversionFactor::new(1.0 / 8.388608));
        self.add_conversion("GB", "Gb", ConversionFactor::new(8.589934592)); // 1024^3 * 8 / 1000^3
        self.add_conversion("Gb", "GB", ConversionFactor::new(1.0 / 8.589934592));
        self.add_conversion("TB", "Tb", ConversionFactor::new(8.796093022208)); // 1024^4 * 8 / 1000^4
        self.add_conversion("Tb", "TB", ConversionFactor::new(1.0 / 8.796093022208));

        // Additional cross-magnitude conversions (bits to bytes)
        // Gb to TB: Gb → GB → TB
        self.add_conversion(
            "Gb",
            "TB",
            ConversionFactor::new(1.0 / (8.589934592 * 1024.0)),
        ); // Gb → GB → TB
        self.add_conversion("TB", "Gb", ConversionFactor::new(8.589934592 * 1024.0));
        // Mb to GB
        self.add_conversion("Mb", "GB", ConversionFactor::new(1.0 / (8.388608 * 1024.0)));
        self.add_conversion("GB", "Mb", ConversionFactor::new(8.388608 * 1024.0));
        // Kb to MB
        self.add_conversion("Kb", "MB", ConversionFactor::new(1.0 / (8.192 * 1024.0)));
        self.add_conversion("MB", "Kb", ConversionFactor::new(8.192 * 1024.0));

        // Token conversions
        self.add_conversion("MTok", "Tok", ConversionFactor::new(1_000_000.0));
        self.add_conversion("Tok", "MTok", ConversionFactor::new(1.0 / 1_000_000.0));
    }
}

impl Default for UnitLibrary {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_are_sorted_and_cover_the_library() {
        let library = UnitLibrary::new();
        let symbols: Vec<&str> = library.symbols().collect();
        assert!(symbols.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(symbols.iter().all(|symbol| library.contains(symbol)));
        for symbol in ["m", "ft", "USD", "GB", "month", "C"] {
            assert!(symbols.contains(&symbol), "missing {symbol}");
        }
    }

    #[test]
    fn test_unit_library_contains_tier1_units() {
        let library = UnitLibrary::new();

        // Length
        assert!(library.contains("m"));
        assert!(library.contains("ft"));
        assert!(library.contains("km"));
        assert!(library.contains("mi"));

        // Mass
        assert!(library.contains("kg"));
        assert!(library.contains("lb"));

        // Time
        assert!(library.contains("s"));
        assert!(library.contains("hr"));

        // Temperature
        assert!(library.contains("C"));
        assert!(library.contains("F"));

        // Currency
        assert!(library.contains("USD"));
        assert!(library.contains("EUR"));
    }

    #[test]
    fn test_length_conversions() {
        let library = UnitLibrary::new();

        // Meters to feet
        let m_to_ft = library.get_conversion("m", "ft").unwrap();
        assert!((m_to_ft.convert(1.0) - 3.28084).abs() < 0.0001);

        // Feet to inches
        let ft_to_in = library.get_conversion("ft", "in").unwrap();
        assert_eq!(ft_to_in.convert(1.0), 12.0);

        // Miles to kilometers
        let mi_to_m = library.get_conversion("mi", "m").unwrap();
        let m_to_km = library.get_conversion("m", "km").unwrap();
        let mi_in_km = m_to_km.convert(mi_to_m.convert(1.0));
        assert!((mi_in_km - 1.60934).abs() < 0.0001);
    }

    #[test]
    fn test_temperature_conversions() {
        let library = UnitLibrary::new();

        // 0°C = 32°F
        let c_to_f = library.get_conversion("C", "F").unwrap();
        assert_eq!(c_to_f.convert(0.0), 32.0);

        // 100°C = 212°F
        assert_eq!(c_to_f.convert(100.0), 212.0);

        // 0°C = 273.15K
        let c_to_k = library.get_conversion("C", "K").unwrap();
        assert_eq!(c_to_k.convert(0.0), 273.15);
    }

    #[test]
    fn test_currency_conversions() {
        let library = UnitLibrary::new();

        // EUR to USD
        let eur_to_usd = library.get_conversion("EUR", "USD").unwrap();
        assert_eq!(eur_to_usd.convert(100.0), 108.0);

        // GBP to USD
        let gbp_to_usd = library.get_conversion("GBP", "USD").unwrap();
        assert_eq!(gbp_to_usd.convert(100.0), 127.0);
    }

    #[test]
    fn test_time_conversions() {
        let library = UnitLibrary::new();

        // Hours to minutes
        let hr_to_min = library.get_conversion("hr", "min").unwrap();
        assert_eq!(hr_to_min.convert(1.0), 60.0);

        // Days to hours
        let day_to_hr = library.get_conversion("day", "hr").unwrap();
        assert_eq!(day_to_hr.convert(1.0), 24.0);
    }

    #[test]
    fn test_library_convert_method() {
        let library = UnitLibrary::new();

        // Test length conversions
        assert_eq!(library.convert(1.0, "m", "cm").unwrap(), 100.0);
        assert_eq!(library.convert(100.0, "cm", "m").unwrap(), 1.0);
        assert!((library.convert(1.0, "m", "ft").unwrap() - 3.28084).abs() < 0.0001);

        // Test mass conversions
        assert_eq!(library.convert(1.0, "kg", "g").unwrap(), 1000.0);
        assert_eq!(library.convert(1000.0, "g", "kg").unwrap(), 1.0);

        // Test time conversions
        assert_eq!(library.convert(1.0, "hr", "min").unwrap(), 60.0);
        assert_eq!(library.convert(60.0, "min", "hr").unwrap(), 1.0);

        // Test temperature conversions
        assert_eq!(library.convert(0.0, "C", "F").unwrap(), 32.0);
        assert_eq!(library.convert(100.0, "C", "F").unwrap(), 212.0);
        assert_eq!(library.convert(0.0, "C", "K").unwrap(), 273.15);

        // Test currency conversions
        assert_eq!(library.convert(100.0, "EUR", "USD").unwrap(), 108.0);
        assert_eq!(library.convert(100.0, "GBP", "USD").unwrap(), 127.0);
    }

    #[test]
    fn test_identity_conversion() {
        let library = UnitLibrary::new();

        // Converting a unit to itself should return the same value
        assert_eq!(library.convert(42.0, "m", "m").unwrap(), 42.0);
        assert_eq!(library.convert(100.0, "kg", "kg").unwrap(), 100.0);
        assert_eq!(library.convert(25.5, "USD", "USD").unwrap(), 25.5);
    }

    #[test]
    fn test_incompatible_conversion() {
        let library = UnitLibrary::new();

        // Cannot convert between different dimensions
        assert!(library.convert(1.0, "m", "kg").is_none());
        assert!(library.convert(1.0, "s", "m").is_none());
        assert!(library.convert(1.0, "USD", "kg").is_none());
    }

    #[test]
    fn test_unknown_unit_conversion() {
        let library = UnitLibrary::new();

        // Unknown units should return None
        assert!(library.convert(1.0, "xyz", "m").is_none());
        assert!(library.convert(1.0, "m", "xyz").is_none());
        assert!(library.convert(1.0, "abc", "xyz").is_none());
    }

    #[test]
    fn test_can_convert() {
        let library = UnitLibrary::new();

        // Compatible units
        assert!(library.can_convert("m", "ft"));
        assert!(library.can_convert("kg", "lb"));
        assert!(library.can_convert("C", "F"));

        // Same unit
        assert!(library.can_convert("m", "m"));

        // Incompatible units
        assert!(!library.can_convert("m", "kg"));
        assert!(!library.can_convert("s", "USD"));

        // Unknown units
        assert!(!library.can_convert("xyz", "m"));
    }

    #[test]
    fn test_conversion_accuracy() {
        let library = UnitLibrary::new();

        // Test round-trip conversions (should be close to original)
        let original = 100.0;
        let converted_ft = library.convert(original, "m", "ft").unwrap();
        let back_to_m = library.convert(converted_ft, "ft", "m").unwrap();
        assert!((original - back_to_m).abs() < 0.0001);

        // Test temperature round-trip
        let temp_c = 25.0;
        let temp_f = library.convert(temp_c, "C", "F").unwrap();
        let back_to_c = library.convert(temp_f, "F", "C").unwrap();
        assert!((temp_c - back_to_c).abs() < 0.0001);
    }

    #[test]
    fn test_multi_hop_precision() {
        let library = UnitLibrary::new();

        // Test mi → yd conversion via multi-hop path (mi → ft → yd)
        // This tests the optimized order of operations: (value × 5280) / 3
        let mi_to_yd = library.convert(1.0, "mi", "yd").unwrap();
        assert_eq!(mi_to_yd, 1760.0, "1 mile should equal exactly 1760 yards");

        // Test the reverse: yd → mi
        let yd_to_mi = library.convert(1760.0, "yd", "mi").unwrap();
        assert_eq!(yd_to_mi, 1.0, "1760 yards should equal exactly 1 mile");

        // Test another multi-hop: in → yd (in → ft → yd)
        // 36 inches = 3 feet = 1 yard
        let in_to_yd = library.convert(36.0, "in", "yd").unwrap();
        assert_eq!(in_to_yd, 1.0, "36 inches should equal exactly 1 yard");
    }

    // Property-based tests for conversion commutativity
    #[cfg(test)]
    mod proptests {
        use super::*;
        use proptest::prelude::*;

        // Define unit pairs for each dimension to test
        const LENGTH_UNITS: &[&str] = &["m", "cm", "mm", "km", "in", "ft", "yd", "mi"];
        const MASS_UNITS: &[&str] = &["g", "kg", "mg", "oz", "lb"];
        const TIME_UNITS: &[&str] = &["s", "min", "hr", "h", "hour", "day", "month", "year"];
        const TEMPERATURE_UNITS: &[&str] = &["C", "F", "K"];
        const CURRENCY_UNITS: &[&str] = &["USD", "EUR", "GBP"];
        const STORAGE_UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB", "b", "Kb", "Mb", "Gb", "Tb"];

        /// Test that converting A → B → A returns the original value (within tolerance)
        fn test_round_trip_conversion(
            library: &UnitLibrary,
            from: &str,
            to: &str,
            value: f64,
            tolerance: f64,
        ) {
            if let Some(forward) = library.convert(value, from, to) {
                if let Some(back) = library.convert(forward, to, from) {
                    let diff = (value - back).abs();
                    let relative_error = if value != 0.0 {
                        diff / value.abs()
                    } else {
                        diff
                    };
                    assert!(
                        relative_error < tolerance,
                        "Round-trip conversion failed: {} {} → {} → {} (got {}, expected {}, error: {})",
                        value, from, to, from, back, value, relative_error
                    );
                }
            }
        }

        proptest! {
            #[test]
            fn prop_length_round_trip(
                value in -1e6..1e6f64,
                from_idx in 0..LENGTH_UNITS.len(),
                to_idx in 0..LENGTH_UNITS.len()
            ) {
                let library = UnitLibrary::new();
                let from = LENGTH_UNITS[from_idx];
                let to = LENGTH_UNITS[to_idx];
                // Use 0.01% tolerance for floating point errors
                test_round_trip_conversion(&library, from, to, value, 1e-4);
            }

            #[test]
            fn prop_mass_round_trip(
                value in -1e6..1e6f64,
                from_idx in 0..MASS_UNITS.len(),
                to_idx in 0..MASS_UNITS.len()
            ) {
                let library = UnitLibrary::new();
                let from = MASS_UNITS[from_idx];
                let to = MASS_UNITS[to_idx];
                test_round_trip_conversion(&library, from, to, value, 1e-4);
            }

            #[test]
            fn prop_time_round_trip(
                value in -1e6..1e6f64,
                from_idx in 0..TIME_UNITS.len(),
                to_idx in 0..TIME_UNITS.len()
            ) {
                let library = UnitLibrary::new();
                let from = TIME_UNITS[from_idx];
                let to = TIME_UNITS[to_idx];
                test_round_trip_conversion(&library, from, to, value, 1e-4);
            }

            #[test]
            fn prop_temperature_round_trip(
                value in -273.15..1e4f64, // Absolute zero minimum for Celsius
                from_idx in 0..TEMPERATURE_UNITS.len(),
                to_idx in 0..TEMPERATURE_UNITS.len()
            ) {
                let library = UnitLibrary::new();
                let from = TEMPERATURE_UNITS[from_idx];
                let to = TEMPERATURE_UNITS[to_idx];
                // Temperature conversions with offsets need slightly higher tolerance
                test_round_trip_conversion(&library, from, to, value, 1e-3);
            }

            #[test]
            fn prop_currency_round_trip(
                value in -1e9..1e9f64,
                from_idx in 0..CURRENCY_UNITS.len(),
                to_idx in 0..CURRENCY_UNITS.len()
            ) {
                let library = UnitLibrary::new();
                let from = CURRENCY_UNITS[from_idx];
                let to = CURRENCY_UNITS[to_idx];
                test_round_trip_conversion(&library, from, to, value, 1e-4);
            }

            #[test]
            fn prop_storage_round_trip(
                value in 0.0..1e15f64, // Storage must be non-negative
                from_idx in 0..STORAGE_UNITS.len(),
                to_idx in 0..STORAGE_UNITS.len()
            ) {
                let library = UnitLibrary::new();
                let from = STORAGE_UNITS[from_idx];
                let to = STORAGE_UNITS[to_idx];
                test_round_trip_conversion(&library, from, to, value, 1e-4);
            }

            /// Test that conversion is commutative: if A→B exists, then B→A should exist
            #[test]
            fn prop_conversion_symmetry(
                from_idx in 0..LENGTH_UNITS.len(),
                to_idx in 0..LENGTH_UNITS.len()
            ) {
                let library = UnitLibrary::new();
                let from = LENGTH_UNITS[from_idx];
                let to = LENGTH_UNITS[to_idx];

                let forward_exists = library.can_convert(from, to);
                let backward_exists = library.can_convert(to, from);

                // If forward conversion exists, backward should also exist (except for same unit)
                if forward_exists && from != to {
                    assert!(backward_exists, "Conversion {} → {} exists but {} → {} doesn't", from, to, to, from);
                }
            }

            /// Test edge cases: zero, very small, very large numbers
            #[test]
            fn prop_zero_conversion(
                from_idx in 0..LENGTH_UNITS.len(),
                to_idx in 0..LENGTH_UNITS.len()
            ) {
                let library = UnitLibrary::new();
                let from = LENGTH_UNITS[from_idx];
                let to = LENGTH_UNITS[to_idx];

                if let Some(result) = library.convert(0.0, from, to) {
                    // Zero should always convert to zero (except temperature with offsets)
                    if !TEMPERATURE_UNITS.contains(&from) {
                        assert_eq!(result, 0.0, "Converting 0 {} to {} should yield 0, got {}", from, to, result);
                    }
                }
            }

            /// Test negative values work correctly
            #[test]
            fn prop_negative_values(
                value in -1e6..-1.0f64,
                from_idx in 0..LENGTH_UNITS.len(),
                to_idx in 0..LENGTH_UNITS.len()
            ) {
                let library = UnitLibrary::new();
                let from = LENGTH_UNITS[from_idx];
                let to = LENGTH_UNITS[to_idx];

                if let Some(converted) = library.convert(value, from, to) {
                    // Negative input should generally give negative output (except temperature)
                    if !TEMPERATURE_UNITS.contains(&from) && value < 0.0 {
                        assert!(converted < 0.0, "Converting negative {} {} to {} should remain negative", value, from, to);
                    }
                }
            }
        }
    }
}
