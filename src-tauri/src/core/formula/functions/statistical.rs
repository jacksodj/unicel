//! Descriptive statistics.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::value::{EvalError, EvalResult};
use crate::core::units::algebra::{is_percentage_unit, transform_unit_exponents};
use crate::core::units::Unit;
use statrs::statistics::{Data, Distribution, OrderStatistics};

pub(super) fn register(registry: &mut FunctionRegistry) {
    registry.builtin(
        FunctionSpec {
            name: "MEDIAN",
            aliases: &[],
            arity: Arity::Any,
            category: Category::Statistical,
            signature: "MEDIAN(value1, [value2], ...)",
            summary: "Middle value of the numbers.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        median,
    );
    registry.builtin(
        FunctionSpec {
            name: "STDEV",
            aliases: &["STDEV.S"],
            arity: Arity::Any,
            category: Category::Statistical,
            signature: "STDEV(value1, value2, ...)",
            summary: "Sample standard deviation.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        stdev,
    );
    registry.builtin(
        FunctionSpec {
            name: "VAR",
            aliases: &["VAR.S"],
            arity: Arity::Any,
            category: Category::Statistical,
            signature: "VAR(value1, value2, ...)",
            summary: "Sample variance.",
            units: "Square of the first value's unit.",
            excel: ExcelExport::Native,
        },
        var,
    );
    registry.builtin(
        FunctionSpec {
            name: "MODE",
            aliases: &["MODE.SNGL"],
            arity: Arity::AtLeast(1),
            category: Category::Statistical,
            signature: "MODE(value1, [value2], ...)",
            summary: "Most frequent number; the earliest one wins a tie, and #N/A when no number repeats.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        mode,
    );
    registry.builtin(
        FunctionSpec {
            name: "STDEV.P",
            aliases: &["STDEVP"],
            arity: Arity::AtLeast(1),
            category: Category::Statistical,
            signature: "STDEV.P(value1, [value2], ...)",
            summary: "Population standard deviation.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        stdev_p,
    );
    registry.builtin(
        FunctionSpec {
            name: "VAR.P",
            aliases: &["VARP"],
            arity: Arity::AtLeast(1),
            category: Category::Statistical,
            signature: "VAR.P(value1, [value2], ...)",
            summary: "Population variance.",
            units: "Square of the first value's unit.",
            excel: ExcelExport::Native,
        },
        var_p,
    );
    registry.builtin(
        FunctionSpec {
            name: "LARGE",
            aliases: &[],
            arity: Arity::Exact(2),
            category: Category::Statistical,
            signature: "LARGE(range, k)",
            summary: "The k-th largest number.",
            units:
                "Unit of the first value; the others are converted to it. k must be dimensionless.",
            excel: ExcelExport::Native,
        },
        large,
    );
    registry.builtin(
        FunctionSpec {
            name: "SMALL",
            aliases: &[],
            arity: Arity::Exact(2),
            category: Category::Statistical,
            signature: "SMALL(range, k)",
            summary: "The k-th smallest number.",
            units:
                "Unit of the first value; the others are converted to it. k must be dimensionless.",
            excel: ExcelExport::Native,
        },
        small,
    );
    registry.builtin(
        FunctionSpec {
            name: "RANK",
            aliases: &["RANK.EQ"],
            arity: Arity::Between(2, 3),
            category: Category::Statistical,
            signature: "RANK(value, range, [order])",
            summary: "Position of a value among the numbers, largest first unless order is non-zero; ties share a rank.",
            units: "Dimensionless. The value is converted to the unit of the range's first number.",
            excel: ExcelExport::Native,
        },
        rank,
    );
    registry.builtin(
        FunctionSpec {
            name: "PERCENTILE",
            aliases: &["PERCENTILE.INC"],
            arity: Arity::Exact(2),
            category: Category::Statistical,
            signature: "PERCENTILE(range, k)",
            summary: "The k-th percentile (k from 0 to 1), interpolating between neighbours.",
            units: "Unit of the first value; the others are converted to it. k is dimensionless or a percentage.",
            excel: ExcelExport::Native,
        },
        percentile,
    );
    registry.builtin(
        FunctionSpec {
            name: "QUARTILE",
            aliases: &["QUARTILE.INC"],
            arity: Arity::Exact(2),
            category: Category::Statistical,
            signature: "QUARTILE(range, quart)",
            summary: "A quartile: quart 0 is the minimum, 2 the median, 4 the maximum.",
            units: "Unit of the first value; the others are converted to it. quart must be dimensionless.",
            excel: ExcelExport::Native,
        },
        quartile,
    );
    registry.builtin(
        FunctionSpec {
            name: "GEOMEAN",
            aliases: &[],
            arity: Arity::AtLeast(1),
            category: Category::Statistical,
            signature: "GEOMEAN(value1, [value2], ...)",
            summary: "Geometric mean of positive numbers.",
            units: "Unit of the first value; the others are converted to it.",
            excel: ExcelExport::Native,
        },
        geomean,
    );
    registry.builtin(
        FunctionSpec {
            name: "CORREL",
            aliases: &[],
            arity: Arity::Exact(2),
            category: Category::Statistical,
            signature: "CORREL(range1, range2)",
            summary: "Pearson correlation coefficient of two ranges.",
            units: "Dimensionless. Within each range, values are converted to the unit of its first paired number.",
            excel: ExcelExport::Native,
        },
        correl,
    );
    registry.builtin(
        FunctionSpec {
            name: "SLOPE",
            aliases: &[],
            arity: Arity::Exact(2),
            category: Category::Statistical,
            signature: "SLOPE(known_ys, known_xs)",
            summary: "Slope of the least-squares line through the points.",
            units: "Unit of the ys divided by the unit of the xs.",
            excel: ExcelExport::Native,
        },
        slope,
    );
    registry.builtin(
        FunctionSpec {
            name: "INTERCEPT",
            aliases: &[],
            arity: Arity::Exact(2),
            category: Category::Statistical,
            signature: "INTERCEPT(known_ys, known_xs)",
            summary: "Where the least-squares line through the points crosses the y axis.",
            units: "Unit of the ys.",
            excel: ExcelExport::Native,
        },
        intercept,
    );
    registry.builtin(
        FunctionSpec {
            name: "FORECAST",
            aliases: &["FORECAST.LINEAR"],
            arity: Arity::Exact(3),
            category: Category::Statistical,
            signature: "FORECAST(x, known_ys, known_xs)",
            summary: "Value of the least-squares line through the points at x.",
            units: "Unit of the ys. x is converted to the unit of the xs.",
            excel: ExcelExport::Native,
        },
        forecast,
    );
}

fn median(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 1)?;
    let mut data = Data::new(numbers);
    Ok(EvalResult::new(data.median(), unit))
}

fn stdev(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 2)?;
    let stdev = Data::new(numbers).std_dev().ok_or_else(|| {
        EvalError::InvalidOperation("Failed to compute standard deviation".to_string())
    })?;
    Ok(EvalResult::new(stdev, unit))
}

fn var(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 2)?;
    let variance = Data::new(numbers)
        .variance()
        .ok_or_else(|| EvalError::InvalidOperation("Failed to compute variance".to_string()))?;
    Ok(EvalResult::new(
        variance,
        transform_unit_exponents(&unit, 2.0),
    ))
}

/// Numbers of a range argument in ascending order, with their common unit.
/// An empty range is an error, as Excel's #NUM!.
fn sorted(scope: &CallScope<'_>, range: &Expr) -> Result<(Vec<f64>, Unit), EvalError> {
    let (mut numbers, unit) = scope.numbers_at_least(std::slice::from_ref(range), 1)?;
    numbers.sort_by(f64::total_cmp);
    Ok((numbers, unit))
}

/// Equality that forgives the rounding a unit conversion introduces.
fn nearly_equal(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
}

fn mode(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers(args)?;
    // Count each distinct number, remembering where it first appeared.
    let mut counts: std::collections::HashMap<u64, (usize, usize)> =
        std::collections::HashMap::new();
    for (index, number) in numbers.iter().enumerate() {
        // Adding 0.0 folds -0.0 into 0.0 so both count as one value.
        let key = (number + 0.0).to_bits();
        counts.entry(key).or_insert((0, index)).0 += 1;
    }
    counts
        .into_values()
        .filter(|(count, _)| *count > 1)
        // Most frequent first; among equals, the earliest in the data.
        .max_by_key(|(count, first)| (*count, std::cmp::Reverse(*first)))
        .map(|(_, first)| EvalResult::new(numbers[first], unit))
        .ok_or_else(|| EvalError::NotAvailable(format!("{}: no value repeats", scope.name())))
}

/// Population variance of at least one number, with the numbers' unit.
fn population_variance(scope: &CallScope<'_>, args: &[Expr]) -> Result<(f64, Unit), EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 1)?;
    let count = numbers.len() as f64;
    let mean = numbers.iter().sum::<f64>() / count;
    let variance = numbers.iter().map(|n| (n - mean).powi(2)).sum::<f64>() / count;
    Ok((variance, unit))
}

fn stdev_p(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (variance, unit) = population_variance(scope, args)?;
    Ok(EvalResult::new(variance.sqrt(), unit))
}

fn var_p(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (variance, unit) = population_variance(scope, args)?;
    Ok(EvalResult::new(
        variance,
        transform_unit_exponents(&unit, 2.0),
    ))
}

/// The 0-based index for a 1-based position `k` among `count` numbers.
fn position(scope: &CallScope<'_>, k: &Expr, count: usize) -> Result<usize, EvalError> {
    let k = scope.integer(k, "k")?;
    usize::try_from(k)
        .ok()
        .filter(|k| (1..=count).contains(k))
        .map(|k| k - 1)
        .ok_or_else(|| {
            EvalError::InvalidOperation(format!(
                "{}: k must be between 1 and {}, got {}",
                scope.name(),
                count,
                k
            ))
        })
}

fn large(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = sorted(scope, &args[0])?;
    let index = position(scope, &args[1], numbers.len())?;
    Ok(EvalResult::new(numbers[numbers.len() - 1 - index], unit))
}

fn small(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = sorted(scope, &args[0])?;
    let index = position(scope, &args[1], numbers.len())?;
    Ok(EvalResult::new(numbers[index], unit))
}

fn rank(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let value = scope.number(&args[0])?;
    let (numbers, unit) = scope.numbers(&args[1..2])?;
    let ascending = match args.get(2) {
        Some(order) => scope.dimensionless(order, "order")? != 0.0,
        None => false,
    };
    if numbers.is_empty() {
        return Err(EvalError::NotAvailable(format!(
            "{}: the range holds no numbers",
            scope.name()
        )));
    }
    let value = scope.arithmetic().align(&value, &unit, scope.name())?;
    if !numbers.iter().any(|n| nearly_equal(*n, value)) {
        return Err(EvalError::NotAvailable(format!(
            "{}: {} is not in the range",
            scope.name(),
            value
        )));
    }
    let ahead = numbers
        .iter()
        .filter(|n| !nearly_equal(**n, value))
        .filter(|n| if ascending { **n < value } else { **n > value })
        .count();
    Ok(EvalResult::scalar((ahead + 1) as f64))
}

/// Excel's inclusive percentile: linear interpolation at `k * (n - 1)`.
fn interpolate(sorted: &[f64], k: f64) -> f64 {
    let position = k * (sorted.len() - 1) as f64;
    let below = position.floor() as usize;
    let fraction = position - below as f64;
    match sorted.get(below + 1) {
        Some(above) if fraction > 0.0 => sorted[below] + fraction * (above - sorted[below]),
        _ => sorted[below],
    }
}

fn percentile(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = sorted(scope, &args[0])?;
    let k = scope.number(&args[1])?;
    if !k.unit.is_dimensionless() && !is_percentage_unit(&k.unit) {
        return Err(EvalError::InvalidOperation(format!(
            "k must be dimensionless, got: {}",
            k.unit
        )));
    }
    let k = k.require_number(scope.name())?;
    if !(0.0..=1.0).contains(&k) {
        return Err(EvalError::InvalidOperation(format!(
            "{}: k must be between 0 and 1, got {}",
            scope.name(),
            k
        )));
    }
    Ok(EvalResult::new(interpolate(&numbers, k), unit))
}

fn quartile(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = sorted(scope, &args[0])?;
    let quart = scope.integer(&args[1], "quart")?;
    if !(0..=4).contains(&quart) {
        return Err(EvalError::InvalidOperation(format!(
            "{}: quart must be 0, 1, 2, 3 or 4, got {}",
            scope.name(),
            quart
        )));
    }
    Ok(EvalResult::new(
        interpolate(&numbers, quart as f64 / 4.0),
        unit,
    ))
}

fn geomean(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (numbers, unit) = scope.numbers_at_least(args, 1)?;
    if let Some(bad) = numbers.iter().find(|n| **n <= 0.0) {
        return Err(EvalError::InvalidOperation(format!(
            "{} requires positive numbers, got {}",
            scope.name(),
            bad
        )));
    }
    let mean_log = numbers.iter().map(|n| n.ln()).sum::<f64>() / numbers.len() as f64;
    Ok(EvalResult::new(mean_log.exp(), unit))
}

/// Paired observations and the sums a least-squares fit needs.
struct Pairs {
    count: f64,
    mean_x: f64,
    mean_y: f64,
    /// Sum of squared deviations of x.
    sxx: f64,
    /// Sum of squared deviations of y.
    syy: f64,
    /// Sum of products of the deviations.
    sxy: f64,
    unit_x: Unit,
    unit_y: Unit,
}

impl Pairs {
    /// Read two ranges cell by cell. They must hold the same number of
    /// cells (#N/A otherwise); a pair is skipped when either cell is not a
    /// number, as in Excel. No usable pair is #DIV/0!.
    fn read(scope: &CallScope<'_>, ys: &Expr, xs: &Expr) -> Result<Self, EvalError> {
        let ys = scope.grid(ys)?;
        let xs = scope.grid(xs)?;
        if ys.len() != xs.len() {
            return Err(EvalError::NotAvailable(format!(
                "{} requires ranges of the same size, got {} and {} cells",
                scope.name(),
                ys.len(),
                xs.len()
            )));
        }
        // A pair needs a number on both sides, so only the positions where
        // `ys` holds something are visited, in order.
        let (ys, xs): (Vec<EvalResult>, Vec<EvalResult>) = ys
            .entries()
            .filter_map(|(index, y)| Some((y.as_number()?, xs.at(index)?.as_number()?)))
            .unzip();
        let (ys, unit_y) = scope.arithmetic().align_all(&ys, scope.name())?;
        let (xs, unit_x) = scope.arithmetic().align_all(&xs, scope.name())?;
        if ys.is_empty() {
            return Err(EvalError::DivisionByZero);
        }

        let count = ys.len() as f64;
        let mean_x = xs.iter().sum::<f64>() / count;
        let mean_y = ys.iter().sum::<f64>() / count;
        let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
        for (x, y) in xs.iter().zip(&ys) {
            sxx += (x - mean_x).powi(2);
            syy += (y - mean_y).powi(2);
            sxy += (x - mean_x) * (y - mean_y);
        }
        Ok(Self {
            count,
            mean_x,
            mean_y,
            sxx,
            syy,
            sxy,
            unit_x,
            unit_y,
        })
    }

    /// Slope of the fitted line as a bare number of `unit_y` per `unit_x`.
    fn slope(&self) -> Result<f64, EvalError> {
        if self.count < 2.0 || self.sxx == 0.0 {
            return Err(EvalError::DivisionByZero);
        }
        Ok(self.sxy / self.sxx)
    }
}

fn correl(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let pairs = Pairs::read(scope, &args[0], &args[1])?;
    let spread = (pairs.sxx * pairs.syy).sqrt();
    if spread == 0.0 {
        return Err(EvalError::DivisionByZero);
    }
    Ok(EvalResult::scalar(pairs.sxy / spread))
}

fn slope(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let pairs = Pairs::read(scope, &args[0], &args[1])?;
    scope.arithmetic().divide(
        &EvalResult::new(pairs.slope()?, pairs.unit_y.clone()),
        &EvalResult::new(1.0, pairs.unit_x.clone()),
    )
}

fn intercept(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let pairs = Pairs::read(scope, &args[0], &args[1])?;
    Ok(EvalResult::new(
        pairs.mean_y - pairs.slope()? * pairs.mean_x,
        pairs.unit_y,
    ))
}

fn forecast(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let x = scope.number(&args[0])?;
    let pairs = Pairs::read(scope, &args[1], &args[2])?;
    let x = scope.arithmetic().align(&x, &pairs.unit_x, scope.name())?;
    Ok(EvalResult::new(
        pairs.mean_y + pairs.slope()? * (x - pairs.mean_x),
        pairs.unit_y,
    ))
}
