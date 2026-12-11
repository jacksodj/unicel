//! Time-value-of-money functions.
//!
//! The formulas and the sign convention are Excel's: money paid out is
//! negative, money received is positive, so the payment on a loan you
//! receive is a negative number.
//!
//! # Units
//! - A rate is a plain number or a percentage (`5%` is the number 0.05).
//!   Period counts, the payment `type` and a `guess` are plain numbers.
//! - Money arguments may carry a unit, normally a currency. All the money
//!   arguments of one call must share a dimension and are converted to the
//!   unit of the first one; an omitted optional amount is zero in that unit.
//!   Amounts that do not share a dimension are treated exactly as
//!   `Arithmetic::align_all` treats the operands of an addition.

use super::{Arity, CallScope, Category, ExcelExport, FunctionRegistry, FunctionSpec};
use crate::core::formula::ast::Expr;
use crate::core::formula::value::{EvalError, EvalResult};
use crate::core::units::algebra::is_percentage_unit;
use crate::core::units::Unit;

const MONEY_RESULT: &str = "Unit of the first money argument; the other money arguments are converted to it. The rate is dimensionless or a percentage; period counts and type are dimensionless.";

pub(super) fn register(registry: &mut FunctionRegistry) {
    let spec = |name, arity, signature, summary, units| FunctionSpec {
        name,
        aliases: &[],
        arity,
        category: Category::Financial,
        signature,
        summary,
        units,
        excel: ExcelExport::Native,
    };

    registry.builtin(
        spec(
            "PMT",
            Arity::Between(3, 5),
            "PMT(rate, nper, pv, [fv], [type])",
            "Payment per period for a loan or investment with constant payments and a constant rate.",
            MONEY_RESULT,
        ),
        pmt,
    );
    registry.builtin(
        spec(
            "PV",
            Arity::Between(3, 5),
            "PV(rate, nper, pmt, [fv], [type])",
            "Present value of a series of constant payments and an optional future value.",
            MONEY_RESULT,
        ),
        pv,
    );
    registry.builtin(
        spec(
            "FV",
            Arity::Between(3, 5),
            "FV(rate, nper, pmt, [pv], [type])",
            "Future value of a series of constant payments and an optional present value.",
            MONEY_RESULT,
        ),
        fv,
    );
    registry.builtin(
        spec(
            "NPV",
            Arity::AtLeast(2),
            "NPV(rate, value1, [value2], ...)",
            "Net present value of cash flows at the end of each period, discounted at a constant rate.",
            "Unit of the first cash flow; the others are converted to it. The rate is dimensionless or a percentage.",
        ),
        npv,
    );
    registry.builtin(
        spec(
            "IRR",
            Arity::Between(1, 2),
            "IRR(values, [guess])",
            "Rate per period at which the net present value of the cash flows is zero.",
            "Dimensionless fraction per period. The cash flows must share a dimension; guess is dimensionless or a percentage.",
        ),
        irr,
    );
    registry.builtin(
        spec(
            "NPER",
            Arity::Between(3, 5),
            "NPER(rate, pmt, pv, [fv], [type])",
            "Number of periods needed to pay off a loan or reach a future value with constant payments.",
            "Dimensionless count of periods. The money arguments must share a dimension; the rate is dimensionless or a percentage.",
        ),
        nper,
    );
    registry.builtin(
        spec(
            "RATE",
            Arity::Between(3, 6),
            "RATE(nper, pmt, pv, [fv], [type], [guess])",
            "Interest rate per period of a loan or investment with constant payments.",
            "Dimensionless fraction per period. The money arguments must share a dimension; nper and type are dimensionless.",
        ),
        rate,
    );
    registry.builtin(
        spec(
            "IPMT",
            Arity::Between(4, 6),
            "IPMT(rate, per, nper, pv, [fv], [type])",
            "Interest part of the payment in a given period.",
            MONEY_RESULT,
        ),
        ipmt,
    );
    registry.builtin(
        spec(
            "PPMT",
            Arity::Between(4, 6),
            "PPMT(rate, per, nper, pv, [fv], [type])",
            "Principal part of the payment in a given period.",
            MONEY_RESULT,
        ),
        ppmt,
    );
    registry.builtin(
        spec(
            "SLN",
            Arity::Exact(3),
            "SLN(cost, salvage, life)",
            "Straight-line depreciation of an asset for one period.",
            "Unit of the cost divided by the unit of the life ($ over year is $/year; a bare life gives the cost's unit). Salvage is converted to the cost's unit.",
        ),
        sln,
    );
}

/// Excel's `#NUM!`.
fn num_error(message: String) -> EvalError {
    EvalError::InvalidOperation(message)
}

/// A rate (or a guess at one): a plain number or a percentage.
fn rate_arg(scope: &CallScope<'_>, expr: &Expr, what: &str) -> Result<f64, EvalError> {
    let value = scope.number(expr)?;
    if !value.unit.is_dimensionless() && !is_percentage_unit(&value.unit) {
        return Err(EvalError::InvalidOperation(format!(
            "{} {} must be dimensionless or a percentage, got: {}",
            scope.name(),
            what,
            value.unit
        )));
    }
    finite(scope, value.require_number(scope.name())?, what)
}

/// A period count or period number: a plain, finite number.
fn plain_arg(scope: &CallScope<'_>, expr: &Expr, what: &str) -> Result<f64, EvalError> {
    let value = scope.dimensionless(expr, &format!("{} {}", scope.name(), what))?;
    finite(scope, value, what)
}

fn finite(scope: &CallScope<'_>, value: f64, what: &str) -> Result<f64, EvalError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(num_error(format!(
            "{} {} must be a finite number",
            scope.name(),
            what
        )))
    }
}

/// The optional argument at `index`, unless it is left out or refers to a
/// blank cell (which Excel treats like an omitted argument).
fn optional<'a>(
    scope: &CallScope<'_>,
    args: &'a [Expr],
    index: usize,
) -> Result<Option<&'a Expr>, EvalError> {
    match args.get(index) {
        Some(expr) if !scope.is_blank(expr)? => Ok(Some(expr)),
        _ => Ok(None),
    }
}

/// Whether payments fall at the start of each period (`type` is non-zero).
fn due_at_start(scope: &CallScope<'_>, args: &[Expr], index: usize) -> Result<bool, EvalError> {
    match optional(scope, args, index)? {
        Some(expr) => Ok(plain_arg(scope, expr, "type")? != 0.0),
        None => Ok(false),
    }
}

/// Evaluate the money arguments of a call and express them in one unit,
/// following the engine's rule for values that must share a unit
/// (`Arithmetic::align_all`: the first value's unit). An omitted argument is
/// zero in that unit.
fn money<const N: usize>(
    scope: &CallScope<'_>,
    args: [Option<&Expr>; N],
) -> Result<([f64; N], Unit), EvalError> {
    let mut present = Vec::with_capacity(N);
    let mut values = Vec::with_capacity(N);
    for (index, arg) in args.into_iter().enumerate() {
        if let Some(expr) = arg {
            present.push(index);
            values.push(scope.number(expr)?);
        }
    }
    let (numbers, unit) = scope.arithmetic().align_all(&values, scope.name())?;
    let mut amounts = [0.0; N];
    for (index, number) in present.into_iter().zip(numbers) {
        amounts[index] = finite(scope, number, "amount")?;
    }
    Ok((amounts, unit))
}

/// The terms of an annuity, as plain numbers in one money unit.
#[derive(Debug, Clone, Copy)]
struct Annuity {
    rate: f64,
    nper: f64,
    due: bool,
}

impl Annuity {
    /// `(1 + rate) ^ nper`.
    fn growth(&self) -> f64 {
        (1.0 + self.rate).powf(self.nper)
    }

    /// Future value of paying 1 per period: `((1+r)^n - 1) / r`, adjusted
    /// for payments at the start of the period. At a zero rate it is `nper`.
    fn payment_factor(&self) -> f64 {
        if self.rate == 0.0 {
            return self.nper;
        }
        // exp_m1/ln_1p keep precision when the rate is tiny.
        let accumulated = (self.nper * self.rate.ln_1p()).exp_m1() / self.rate;
        if self.due {
            accumulated * (1.0 + self.rate)
        } else {
            accumulated
        }
    }

    fn fv(&self, pmt: f64, pv: f64) -> f64 {
        -(pv * self.growth() + pmt * self.payment_factor())
    }

    fn pv(&self, pmt: f64, fv: f64) -> f64 {
        -(fv + pmt * self.payment_factor()) / self.growth()
    }

    fn pmt(&self, pv: f64, fv: f64) -> f64 {
        -(fv + pv * self.growth()) / self.payment_factor()
    }

    /// Interest paid in period `per` (1-based), given the payment.
    fn ipmt(&self, per: f64, pmt: f64, pv: f64) -> f64 {
        // The balance the interest of this period is charged on.
        let balance = if per == 1.0 {
            if self.due {
                0.0
            } else {
                -pv
            }
        } else if self.due {
            let earlier = Annuity {
                nper: per - 2.0,
                ..*self
            };
            earlier.fv(pmt, pv) - pmt
        } else {
            let earlier = Annuity {
                nper: per - 1.0,
                ..*self
            };
            earlier.fv(pmt, pv)
        };
        balance * self.rate
    }
}

/// Reject a result that overflowed or is undefined (Excel's `#NUM!`).
fn checked(scope: &CallScope<'_>, value: f64, unit: Unit) -> Result<EvalResult, EvalError> {
    if value.is_finite() {
        Ok(EvalResult::new(value, unit))
    } else {
        Err(num_error(format!(
            "{} has no finite result for these arguments",
            scope.name()
        )))
    }
}

/// Read `rate`, `nper` and `type` (at the given positions) into an annuity.
fn annuity(
    scope: &CallScope<'_>,
    args: &[Expr],
    rate_index: usize,
    nper_index: usize,
    type_index: usize,
) -> Result<Annuity, EvalError> {
    let rate = rate_arg(scope, &args[rate_index], "rate")?;
    if rate <= -1.0 {
        return Err(num_error(format!(
            "{} rate must be greater than -100%",
            scope.name()
        )));
    }
    Ok(Annuity {
        rate,
        nper: plain_arg(scope, &args[nper_index], "nper")?,
        due: due_at_start(scope, args, type_index)?,
    })
}

fn pmt(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let terms = annuity(scope, args, 0, 1, 4)?;
    let ([pv, fv], unit) = money(scope, [Some(&args[2]), optional(scope, args, 3)?])?;
    require_periods(scope, &terms)?;
    checked(scope, terms.pmt(pv, fv), unit)
}

fn pv(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let terms = annuity(scope, args, 0, 1, 4)?;
    let ([pmt, fv], unit) = money(scope, [Some(&args[2]), optional(scope, args, 3)?])?;
    checked(scope, terms.pv(pmt, fv), unit)
}

fn fv(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let terms = annuity(scope, args, 0, 1, 4)?;
    let ([pmt, pv], unit) = money(scope, [Some(&args[2]), optional(scope, args, 3)?])?;
    checked(scope, terms.fv(pmt, pv), unit)
}

/// A payment cannot be spread over zero periods.
fn require_periods(scope: &CallScope<'_>, terms: &Annuity) -> Result<(), EvalError> {
    if terms.nper == 0.0 {
        return Err(num_error(format!("{} nper must not be zero", scope.name())));
    }
    Ok(())
}

/// Read the arguments shared by IPMT and PPMT and return
/// `(interest, payment, unit)`.
fn payment_split(scope: &CallScope<'_>, args: &[Expr]) -> Result<(f64, f64, Unit), EvalError> {
    let terms = annuity(scope, args, 0, 2, 5)?;
    let per = plain_arg(scope, &args[1], "per")?;
    let ([pv, fv], unit) = money(scope, [Some(&args[3]), optional(scope, args, 4)?])?;
    require_periods(scope, &terms)?;
    if per < 1.0 || per > terms.nper {
        return Err(num_error(format!(
            "{} per must be between 1 and nper ({}), got: {}",
            scope.name(),
            terms.nper,
            per
        )));
    }
    let payment = terms.pmt(pv, fv);
    Ok((terms.ipmt(per, payment, pv), payment, unit))
}

fn ipmt(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (interest, _, unit) = payment_split(scope, args)?;
    checked(scope, interest, unit)
}

fn ppmt(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (interest, payment, unit) = payment_split(scope, args)?;
    checked(scope, payment - interest, unit)
}

fn nper(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let rate = rate_arg(scope, &args[0], "rate")?;
    let due = due_at_start(scope, args, 4)?;
    let ([pmt, pv, fv], _) = money(
        scope,
        [Some(&args[1]), Some(&args[2]), optional(scope, args, 3)?],
    )?;

    if rate == 0.0 {
        if pmt == 0.0 {
            return Err(EvalError::DivisionByZero);
        }
        return checked(scope, -(pv + fv) / pmt, Unit::dimensionless());
    }
    if rate <= -1.0 {
        return Err(num_error(
            "NPER rate must be greater than -100%".to_string(),
        ));
    }
    // Solve pv*(1+r)^n + z*((1+r)^n - 1) + fv = 0 for n, where z is the
    // payment capitalised at the rate.
    let z = pmt * if due { 1.0 + rate } else { 1.0 } / rate;
    let ratio = (z - fv) / (z + pv);
    if !ratio.is_finite() || ratio <= 0.0 {
        return Err(num_error(
            "NPER: these payments never reach the future value".to_string(),
        ));
    }
    checked(scope, ratio.ln() / rate.ln_1p(), Unit::dimensionless())
}

fn npv(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let rate = rate_arg(scope, &args[0], "rate")?;
    let (flows, unit) = scope.numbers(&args[1..])?;
    if rate == -1.0 {
        return Err(EvalError::DivisionByZero);
    }
    checked(scope, present_value(&flows, rate, 1), unit)
}

/// Sum of the flows discounted at `rate`, the first one by `first_period`
/// periods.
fn present_value(flows: &[f64], rate: f64, first_period: i32) -> f64 {
    let base = 1.0 + rate;
    flows
        .iter()
        .zip(first_period..)
        .map(|(flow, period)| flow / base.powi(period))
        .sum()
}

fn irr(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let (flows, _) = scope.numbers(&args[..1])?;
    let guess = match optional(scope, args, 1)? {
        Some(expr) => rate_arg(scope, expr, "guess")?,
        None => 0.1,
    };
    if !flows.iter().any(|&f| f > 0.0) || !flows.iter().any(|&f| f < 0.0) {
        return Err(num_error(
            "IRR needs at least one positive and one negative cash flow".to_string(),
        ));
    }
    if flows.iter().any(|f| !f.is_finite()) {
        return Err(num_error("IRR cash flows must be finite".to_string()));
    }
    let scale = flows.iter().map(|f| f.abs()).sum::<f64>();
    let root = solve_rate(|r| present_value(&flows, r, 0), guess, scale)
        .ok_or_else(|| num_error("IRR did not converge".to_string()))?;
    Ok(EvalResult::scalar(root))
}

fn rate(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let nper = plain_arg(scope, &args[0], "nper")?;
    let due = due_at_start(scope, args, 4)?;
    let guess = match optional(scope, args, 5)? {
        Some(expr) => rate_arg(scope, expr, "guess")?,
        None => 0.1,
    };
    let ([pmt, pv, fv], _) = money(
        scope,
        [Some(&args[1]), Some(&args[2]), optional(scope, args, 3)?],
    )?;
    if nper <= 0.0 {
        return Err(num_error("RATE nper must be positive".to_string()));
    }

    // The balance left after nper periods; the rate is where it is zero.
    let balance = |rate: f64| {
        let terms = Annuity { rate, nper, due };
        pv * terms.growth() + pmt * terms.payment_factor() + fv
    };
    let scale = pv.abs() + fv.abs() + (pmt * nper).abs();
    if scale == 0.0 {
        return Err(num_error("RATE needs a non-zero amount".to_string()));
    }
    let root = solve_rate(balance, guess, scale)
        .ok_or_else(|| num_error("RATE did not converge".to_string()))?;
    Ok(EvalResult::scalar(root))
}

/// Find a rate above -100% where `f` is zero: Newton's method from the
/// guess, then a bracketing search with bisection if Newton fails.
///
/// `scale` is the size of the amounts involved; a root is accepted when the
/// residual is negligible against it.
fn solve_rate(f: impl Fn(f64) -> f64, guess: f64, scale: f64) -> Option<f64> {
    const LOWEST: f64 = -1.0 + 1e-9;
    let tolerance = scale * 1e-9;
    let is_root = |rate: f64| {
        let residual = f(rate);
        residual.is_finite() && residual.abs() <= tolerance
    };

    // Newton with a numerical derivative.
    let mut rate = guess;
    for _ in 0..60 {
        if !rate.is_finite() || rate <= -1.0 {
            break;
        }
        let value = f(rate);
        if !value.is_finite() {
            break;
        }
        let step = 1e-6 * rate.abs().max(1.0);
        let slope = (f(rate + step) - f((rate - step).max(LOWEST)))
            / (rate + step - (rate - step).max(LOWEST));
        if !slope.is_finite() || slope == 0.0 {
            break;
        }
        let next = rate - value / slope;
        if (next - rate).abs() <= 1e-12 * next.abs().max(1.0) {
            if next > -1.0 && is_root(next) {
                return Some(next);
            }
            break;
        }
        rate = next;
    }

    // Look for a sign change on a grid that is dense near zero and reaches
    // from just above -100% to very large rates, preferring the bracket
    // closest to the guess.
    let mut grid = vec![LOWEST];
    grid.extend((1..200).map(|i| -1.0 + f64::from(i) * 0.005));
    grid.extend((0..=200).map(|i| f64::from(i) * 0.005));
    grid.extend((1..=90).map(|i| 1.0 + f64::from(i) * 0.1));
    grid.extend((1..=12).map(|i| 10f64.powi(i)));
    let values: Vec<f64> = grid.iter().map(|&r| f(r)).collect();

    let mut best: Option<(f64, f64, f64)> = None;
    for (rates, results) in grid.windows(2).zip(values.windows(2)) {
        let (low, high) = (rates[0], rates[1]);
        let (at_low, at_high) = (results[0], results[1]);
        if !at_low.is_finite() || !at_high.is_finite() {
            continue;
        }
        if at_low == 0.0 {
            return Some(low);
        }
        if at_high == 0.0 {
            return Some(high);
        }
        if (at_low < 0.0) != (at_high < 0.0) {
            let distance = ((low + high) / 2.0 - guess).abs();
            if best.is_none_or(|(_, _, d)| distance < d) {
                best = Some((low, high, distance));
            }
        }
    }
    let (mut low, mut high, _) = best?;
    let low_is_negative = f(low) < 0.0;
    for _ in 0..200 {
        let middle = (low + high) / 2.0;
        if middle == low || middle == high {
            break;
        }
        if (f(middle) < 0.0) == low_is_negative {
            low = middle;
        } else {
            high = middle;
        }
    }
    let root = (low + high) / 2.0;
    is_root(root).then_some(root)
}

fn sln(scope: &CallScope<'_>, args: &[Expr]) -> Result<EvalResult, EvalError> {
    let ([cost, salvage], unit) = money(scope, [Some(&args[0]), Some(&args[1])])?;
    let life = scope.number(&args[2])?;
    scope
        .arithmetic()
        .divide(&EvalResult::new(cost - salvage, unit), &life)
}
