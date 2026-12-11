# Formula functions

Generated from the function registry by `cargo run --example function_catalog`. Do not edit by hand; a test fails when this file is out of date.

Unicel provides 54 functions. 46 of the 150 functions in the Excel baseline are implemented.

## Excel baseline

The baseline is the set of Excel functions needed for everyday spreadsheet work (`core/formula/functions/baseline.rs`).

| Category | Implemented | Missing |
| --- | --- | --- |
| Math | ABS, SIGN, SQRT, POWER, MOD, ROUND, TRUNC, CEILING, FLOOR | ROUNDUP, ROUNDDOWN, INT, MROUND, EVEN, ODD, EXP, LN, LOG, LOG10, PI, SIN, COS, TAN, ASIN, ACOS, ATAN, ATAN2, DEGREES, RADIANS, PRODUCT, SUMPRODUCT, SUMSQ, QUOTIENT, GCD, LCM, FACT, COMBIN, RAND, RANDBETWEEN |
| Aggregate | SUM, AVERAGE, COUNT, MIN, MAX | COUNTA, COUNTBLANK, SUMIF, SUMIFS, COUNTIF, COUNTIFS, AVERAGEIF, AVERAGEIFS, MAXIFS, MINIFS |
| Statistical | MEDIAN, STDEV, VAR | MODE, STDEV.S, STDEV.P, VAR.S, VAR.P, LARGE, SMALL, RANK, PERCENTILE, QUARTILE, GEOMEAN, CORREL, SLOPE, INTERCEPT, FORECAST |
| Logical | IF, AND, OR, NOT | IFS, SWITCH, XOR, IFERROR, IFNA, TRUE, FALSE |
| Information | none | ISNUMBER, ISTEXT, ISBLANK, ISERROR, ISERR, ISNA, ISEVEN, ISODD, NA, N |
| Text | none | CONCATENATE, CONCAT, TEXTJOIN, LEFT, RIGHT, MID, LEN, UPPER, LOWER, PROPER, TRIM, SUBSTITUTE, REPLACE, FIND, SEARCH, REPT, EXACT, TEXT, VALUE, T, CHAR, CODE |
| Lookup | none | VLOOKUP, HLOOKUP, XLOOKUP, INDEX, MATCH, CHOOSE, ROWS, COLUMNS, ROW, COLUMN |
| Financial | PMT, PV, FV, NPV, IRR, NPER, RATE, IPMT, PPMT, SLN | none |
| Date and time | TODAY, NOW, DATE, YEAR, MONTH, DAY, WEEKDAY, EDATE, EOMONTH, DATEDIF, DAYS, TIME, HOUR, MINUTE, SECOND | none |

## Reference

Every value is a number with a unit. The Units column says how a function's result unit follows from its arguments.

### Math

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `ABS(value)` | Absolute value. | Same unit as the argument. | exactly 1 argument | Same function |
| `CEILING(value, [significance])` (also `CEIL`) | Rounds up to an integer, or to a multiple of significance. | Same unit as the value; significance is converted to it. | 1 to 2 arguments | Rewritten by the exporter |
| `FLOOR(value)` | Rounds down to an integer. | Same unit as the argument. | exactly 1 argument | Rewritten by the exporter |
| `MOD(dividend, divisor)` | Remainder after division. | Unit of the dividend; the divisor is converted to it. | exactly 2 arguments | Same function |
| `POWER(base, exponent)` | Raises the base to a dimensionless exponent. | Unit exponents are multiplied by the exponent (m to the 2 is m^2). | exactly 2 arguments | Same function |
| `ROUND(value, [decimals])` | Rounds to a number of decimal places (0 by default). | Same unit as the argument. | 1 to 2 arguments | Rewritten by the exporter |
| `SIGN(value)` | -1, 0 or 1 according to the sign of the value. | Dimensionless. | exactly 1 argument | Same function |
| `SQRT(value)` | Square root. | Unit exponents are halved (m^2 becomes m). | exactly 1 argument | Same function |
| `TRUNC(value)` | Drops the fractional part. | Same unit as the argument. | exactly 1 argument | Same function |

### Aggregate

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `AVERAGE(value1, [value2], ...)` | Arithmetic mean of numbers. | Unit of the first value; the others are converted to it. | at least 1 argument | Same function |
| `COUNT(value1, [value2], ...)` | Counts numeric cells in ranges, plus each other argument. | Dimensionless. | any number of arguments | Same function |
| `MAX(value1, [value2], ...)` | Largest number. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |
| `MIN(value1, [value2], ...)` | Smallest number. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |
| `SUM(value1, [value2], ...)` | Adds numbers. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |

### Statistical

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `MEDIAN(value1, [value2], ...)` | Middle value of the numbers. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |
| `STDEV(value1, value2, ...)` | Sample standard deviation. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |
| `VAR(value1, value2, ...)` | Sample variance. | Square of the first value's unit. | any number of arguments | Same function |

### Logical

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `AND(condition1, [condition2], ...)` | True when every condition is true. | Dimensionless (1 for true, 0 for false). | at least 1 argument | Same function |
| `EQ(left, right)` | True when the two values are equal. | Dimensionless (1 or 0). Operands must share a dimension; the right is converted to the left's unit. | exactly 2 arguments | Exported as the `=` operator |
| `GT(left, right)` | True when left is greater than right. | Dimensionless (1 or 0). Operands must share a dimension; the right is converted to the left's unit. | exactly 2 arguments | Exported as the `>` operator |
| `GTE(left, right)` | True when left is greater than or equal to right. | Dimensionless (1 or 0). Operands must share a dimension; the right is converted to the left's unit. | exactly 2 arguments | Exported as the `>=` operator |
| `IF(condition, value_if_true, value_if_false)` | Returns one of two values depending on a condition. | Unit of whichever branch is returned. | exactly 3 arguments | Same function |
| `LT(left, right)` | True when left is less than right. | Dimensionless (1 or 0). Operands must share a dimension; the right is converted to the left's unit. | exactly 2 arguments | Exported as the `<` operator |
| `LTE(left, right)` | True when left is less than or equal to right. | Dimensionless (1 or 0). Operands must share a dimension; the right is converted to the left's unit. | exactly 2 arguments | Exported as the `<=` operator |
| `NE(left, right)` | True when the two values differ. | Dimensionless (1 or 0). Operands must share a dimension; the right is converted to the left's unit. | exactly 2 arguments | Exported as the `<>` operator |
| `NOT(condition)` | Reverses a condition. | Dimensionless (1 for true, 0 for false). | exactly 1 argument | Same function |
| `OR(condition1, [condition2], ...)` | True when any condition is true. | Dimensionless (1 for true, 0 for false). | at least 1 argument | Same function |

### Financial

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `FV(rate, nper, pmt, [pv], [type])` | Future value of a series of constant payments and an optional present value. | Unit of the first money argument; the other money arguments are converted to it. The rate is dimensionless or a percentage; period counts and type are dimensionless. | 3 to 5 arguments | Same function |
| `IPMT(rate, per, nper, pv, [fv], [type])` | Interest part of the payment in a given period. | Unit of the first money argument; the other money arguments are converted to it. The rate is dimensionless or a percentage; period counts and type are dimensionless. | 4 to 6 arguments | Same function |
| `IRR(values, [guess])` | Rate per period at which the net present value of the cash flows is zero. | Dimensionless fraction per period. The cash flows must share a dimension; guess is dimensionless or a percentage. | 1 to 2 arguments | Same function |
| `NPER(rate, pmt, pv, [fv], [type])` | Number of periods needed to pay off a loan or reach a future value with constant payments. | Dimensionless count of periods. The money arguments must share a dimension; the rate is dimensionless or a percentage. | 3 to 5 arguments | Same function |
| `NPV(rate, value1, [value2], ...)` | Net present value of cash flows at the end of each period, discounted at a constant rate. | Unit of the first cash flow; the others are converted to it. The rate is dimensionless or a percentage. | at least 2 arguments | Same function |
| `PMT(rate, nper, pv, [fv], [type])` | Payment per period for a loan or investment with constant payments and a constant rate. | Unit of the first money argument; the other money arguments are converted to it. The rate is dimensionless or a percentage; period counts and type are dimensionless. | 3 to 5 arguments | Same function |
| `PPMT(rate, per, nper, pv, [fv], [type])` | Principal part of the payment in a given period. | Unit of the first money argument; the other money arguments are converted to it. The rate is dimensionless or a percentage; period counts and type are dimensionless. | 4 to 6 arguments | Same function |
| `PV(rate, nper, pmt, [fv], [type])` | Present value of a series of constant payments and an optional future value. | Unit of the first money argument; the other money arguments are converted to it. The rate is dimensionless or a percentage; period counts and type are dimensionless. | 3 to 5 arguments | Same function |
| `RATE(nper, pmt, pv, [fv], [type], [guess])` | Interest rate per period of a loan or investment with constant payments. | Dimensionless fraction per period. The money arguments must share a dimension; nper and type are dimensionless. | 3 to 6 arguments | Same function |
| `SLN(cost, salvage, life)` | Straight-line depreciation of an asset for one period. | Unit of the cost divided by the unit of the life ($ over year is $/year; a bare life gives the cost's unit). Salvage is converted to the cost's unit. | exactly 3 arguments | Same function |

### Date and time

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `DATE(year, month, day)` | Serial number of a date; months and days outside their normal range roll over. | Dimensionless serial day number. Year, month and day must be dimensionless. | exactly 3 arguments | Same function |
| `DATEDIF(start_date, end_date, unit)` | Difference between two dates in complete years ("Y"), months ("M") or days ("D"), or the remainder in days ("MD", "YD") or months ("YM"). | A time unit matching the request: year for "Y", month for "M" and "YM", day for "D", "MD" and "YD"; Excel returns a bare number. | exactly 3 arguments | Same function |
| `DAY(date)` | Day of the month of a date, 1 to 31. | Dimensionless. The date is a dimensionless serial number or ISO date text. | exactly 1 argument | Same function |
| `DAYS(end_date, start_date)` | Number of whole days from the start date to the end date. | Days (the day time unit), so the result converts to weeks or hours; Excel returns a bare number. Dates are dimensionless serial numbers or ISO date text. | exactly 2 arguments | Same function |
| `EDATE(start_date, months)` | The date a number of months after (or before) a date, kept within the month's last day. | Dimensionless serial day number. Months must be dimensionless. | exactly 2 arguments | Same function |
| `EOMONTH(start_date, months)` | The last day of the month a number of months after (or before) a date. | Dimensionless serial day number. Months must be dimensionless. | exactly 2 arguments | Same function |
| `HOUR(time)` | Hour of a time, 0 to 23. | Dimensionless. The time is a dimensionless serial number or ISO date-time text. | exactly 1 argument | Same function |
| `MINUTE(time)` | Minute of a time, 0 to 59. | Dimensionless. The time is a dimensionless serial number or ISO date-time text. | exactly 1 argument | Same function |
| `MONTH(date)` | Month of a date, 1 to 12. | Dimensionless. The date is a dimensionless serial number or ISO date text. | exactly 1 argument | Same function |
| `NOW()` | Serial number of the current date and time. | Dimensionless serial day number; the fraction is the time of day. | exactly 0 arguments | Same function |
| `SECOND(time)` | Second of a time, 0 to 59. | Dimensionless. The time is a dimensionless serial number or ISO date-time text. | exactly 1 argument | Same function |
| `TIME(hour, minute, second)` | Fraction of a day for a time; values past 24 hours wrap around. | Dimensionless fraction of a day. Hour, minute and second must be dimensionless. | exactly 3 arguments | Same function |
| `TODAY()` | Serial number of the current date. | Dimensionless serial day number. | exactly 0 arguments | Same function |
| `WEEKDAY(date, [return_type])` | Day of the week as a number; return_type 1 counts Sunday as 1, 2 counts Monday as 1, 3 counts Monday as 0. | Dimensionless. The date is a dimensionless serial number or ISO date text; return_type is dimensionless. | 1 to 2 arguments | Same function |
| `YEAR(date)` | Year of a date. | Dimensionless. The date is a dimensionless serial number or ISO date text. | exactly 1 argument | Same function |

### Units

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `CONVERT(value, target_unit)` | Converts a value to another unit of the same dimension. The target is written as a unit literal (1km) or a cell reference. | The target unit. | exactly 2 arguments | Rewritten by the exporter |
| `PERCENT(value)` | Marks a fraction as a percentage (0.15 displays as 15%). | Percent (%). | exactly 1 argument | Rewritten by the exporter |

