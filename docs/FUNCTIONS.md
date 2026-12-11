# Formula functions

Generated from the function registry by `cargo run --example function_catalog`. Do not edit by hand; a test fails when this file is out of date.

Unicel provides 29 functions. 21 of the 150 functions in the Excel baseline are implemented.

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
| Financial | none | PMT, PV, FV, NPV, IRR, NPER, RATE, IPMT, PPMT, SLN |
| Date and time | none | TODAY, NOW, DATE, YEAR, MONTH, DAY, WEEKDAY, EDATE, EOMONTH, DATEDIF, DAYS, TIME, HOUR, MINUTE, SECOND |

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

### Units

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `CONVERT(value, target_unit)` | Converts a value to another unit of the same dimension. The target is written as a unit literal (1km) or a cell reference. | The target unit. | exactly 2 arguments | Rewritten by the exporter |
| `PERCENT(value)` | Marks a fraction as a percentage (0.15 displays as 15%). | Percent (%). | exactly 1 argument | Rewritten by the exporter |

