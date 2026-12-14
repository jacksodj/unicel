# Formula functions

Generated from the function registry by `cargo run -p unicel-core --example function_catalog`. Do not edit by hand; a test fails when this file is out of date.

Unicel provides 159 functions. 150 of the 150 functions in the Excel baseline are implemented.

## Excel baseline

The baseline is the set of Excel functions needed for everyday spreadsheet work (`crates/unicel-core/src/formula/functions/baseline.rs`).

| Category | Implemented | Missing |
| --- | --- | --- |
| Math | ABS, SIGN, SQRT, POWER, MOD, ROUND, ROUNDUP, ROUNDDOWN, TRUNC, INT, CEILING, FLOOR, MROUND, EVEN, ODD, EXP, LN, LOG, LOG10, PI, SIN, COS, TAN, ASIN, ACOS, ATAN, ATAN2, DEGREES, RADIANS, PRODUCT, SUMPRODUCT, SUMSQ, QUOTIENT, GCD, LCM, FACT, COMBIN, RAND, RANDBETWEEN | none |
| Aggregate | SUM, AVERAGE, COUNT, COUNTA, COUNTBLANK, MIN, MAX, SUMIF, SUMIFS, COUNTIF, COUNTIFS, AVERAGEIF, AVERAGEIFS, MAXIFS, MINIFS | none |
| Statistical | MEDIAN, MODE, STDEV, STDEV.S, STDEV.P, VAR, VAR.S, VAR.P, LARGE, SMALL, RANK, PERCENTILE, QUARTILE, GEOMEAN, CORREL, SLOPE, INTERCEPT, FORECAST | none |
| Logical | IF, IFS, SWITCH, AND, OR, NOT, XOR, IFERROR, IFNA, TRUE, FALSE | none |
| Information | ISNUMBER, ISTEXT, ISBLANK, ISERROR, ISERR, ISNA, ISEVEN, ISODD, NA, N | none |
| Text | CONCATENATE, CONCAT, TEXTJOIN, LEFT, RIGHT, MID, LEN, UPPER, LOWER, PROPER, TRIM, SUBSTITUTE, REPLACE, FIND, SEARCH, REPT, EXACT, TEXT, VALUE, T, CHAR, CODE | none |
| Lookup | VLOOKUP, HLOOKUP, XLOOKUP, INDEX, MATCH, CHOOSE, ROWS, COLUMNS, ROW, COLUMN | none |
| Financial | PMT, PV, FV, NPV, IRR, NPER, RATE, IPMT, PPMT, SLN | none |
| Date and time | TODAY, NOW, DATE, YEAR, MONTH, DAY, WEEKDAY, EDATE, EOMONTH, DATEDIF, DAYS, TIME, HOUR, MINUTE, SECOND | none |

## Reference

Every value is a number with a unit. The Units column says how a function's result unit follows from its arguments.

### Math

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `ABS(value)` | Absolute value. | Same unit as the argument. | exactly 1 argument | Same function |
| `ACOS(value)` | Arccosine, in radians, of a number from -1 to 1. | The argument must be dimensionless; the result is a dimensionless number of radians. | exactly 1 argument | Same function |
| `ASIN(value)` | Arcsine, in radians, of a number from -1 to 1. | The argument must be dimensionless; the result is a dimensionless number of radians. | exactly 1 argument | Same function |
| `ATAN(value)` | Arctangent in radians. | The argument must be dimensionless; the result is a dimensionless number of radians. | exactly 1 argument | Same function |
| `ATAN2(x_num, y_num)` | Angle in radians from the x-axis to the point (x_num, y_num). | The arguments must be dimensionless; the result is a dimensionless number of radians. | exactly 2 arguments | Same function |
| `CEILING(value, [significance])` (also `CEIL`) | Rounds up to an integer, or to a multiple of significance. | Same unit as the value; significance is converted to it. | 1 to 2 arguments | Rewritten by the exporter |
| `COMBIN(number, number_chosen)` | Number of ways to choose number_chosen items from number items, ignoring order. | The arguments must be dimensionless; the result is dimensionless. | exactly 2 arguments | Same function |
| `COS(angle)` | Cosine of an angle in radians. | The angle is a dimensionless number of radians; the result is dimensionless. | exactly 1 argument | Same function |
| `DEGREES(angle)` | Converts radians to degrees. | The angle is a dimensionless number of radians; the result is a dimensionless number of degrees. | exactly 1 argument | Same function |
| `EVEN(value)` | Rounds away from zero to the nearest even integer. | Same unit as the argument. | exactly 1 argument | Same function |
| `EXP(value)` | e raised to the power of the value. | The argument must be dimensionless; the result is dimensionless. | exactly 1 argument | Same function |
| `FACT(number)` | Factorial of a non-negative number, truncated to an integer (170 at most). | The argument must be dimensionless; the result is dimensionless. | exactly 1 argument | Same function |
| `FLOOR(value, [significance])` | Rounds down to an integer, or to a multiple of significance. | Same unit as the value; significance is converted to it. | 1 to 2 arguments | Rewritten by the exporter |
| `GCD(value1, [value2], ...)` | Greatest common divisor of non-negative numbers, truncated to integers. | The values must be dimensionless; the result is dimensionless. | at least 1 argument | Same function |
| `INT(value)` | Rounds down to the nearest integer (toward negative infinity). | Same unit as the argument. | exactly 1 argument | Same function |
| `LCM(value1, [value2], ...)` | Least common multiple of non-negative numbers, truncated to integers. | The values must be dimensionless; the result is dimensionless. | at least 1 argument | Same function |
| `LN(value)` | Natural logarithm of a positive number. | The argument must be dimensionless; the result is dimensionless. | exactly 1 argument | Same function |
| `LOG(value, [base])` | Logarithm of a positive number in a base (10 by default). | The arguments must be dimensionless; the result is dimensionless. | 1 to 2 arguments | Same function |
| `LOG10(value)` | Base-10 logarithm of a positive number. | The argument must be dimensionless; the result is dimensionless. | exactly 1 argument | Same function |
| `MOD(dividend, divisor)` | Remainder after division, with the sign of the divisor. | Unit of the dividend; the divisor is converted to it. | exactly 2 arguments | Same function |
| `MROUND(value, multiple)` | Rounds to the nearest multiple; value and multiple must have the same sign. | Same unit as the value; the multiple is converted to it. | exactly 2 arguments | Same function |
| `ODD(value)` | Rounds away from zero to the nearest odd integer. | Same unit as the argument. | exactly 1 argument | Same function |
| `PI()` | The constant pi. | Dimensionless. | exactly 0 arguments | Same function |
| `POWER(base, exponent)` | Raises the base to a dimensionless exponent. | Unit exponents are multiplied by the exponent (m to the 2 is m^2). | exactly 2 arguments | Same function |
| `PRODUCT(value1, [value2], ...)` | Multiplies all the values; ranges contribute their numeric cells, and no values at all give 0. | Units multiply and cancel as with * (2 m times 3 m is 6 m^2). | at least 1 argument | Same function |
| `QUOTIENT(numerator, denominator)` | Integer part of a division. | Units divide and cancel as with / (7 m over 2 s is 3 m/s). | exactly 2 arguments | Same function |
| `RADIANS(angle)` | Converts degrees to radians. | The angle is a dimensionless number of degrees; the result is a dimensionless number of radians. | exactly 1 argument | Same function |
| `RAND()` | A random number, at least 0 and less than 1, new on every evaluation. | Dimensionless. | exactly 0 arguments | Same function |
| `RANDBETWEEN(bottom, top)` | A random whole number from bottom to top, both included. | Unit of bottom; top is converted to it. | exactly 2 arguments | Same function |
| `ROUND(value, [decimals])` | Rounds half away from zero to a number of decimal places (0 by default). | Same unit as the value; the number of places must be dimensionless. | 1 to 2 arguments | Rewritten by the exporter |
| `ROUNDDOWN(value, [digits])` | Rounds toward zero to a number of decimal places (0 by default). | Same unit as the value; the number of places must be dimensionless. | 1 to 2 arguments | Rewritten by the exporter |
| `ROUNDUP(value, [digits])` | Rounds away from zero to a number of decimal places (0 by default). | Same unit as the value; the number of places must be dimensionless. | 1 to 2 arguments | Rewritten by the exporter |
| `SIGN(value)` | -1, 0 or 1 according to the sign of the value. | Dimensionless. | exactly 1 argument | Same function |
| `SIN(angle)` | Sine of an angle in radians. | The angle is a dimensionless number of radians; the result is dimensionless. | exactly 1 argument | Same function |
| `SQRT(value)` | Square root. | Unit exponents are halved (m^2 becomes m). | exactly 1 argument | Same function |
| `SUMPRODUCT(range1, [range2], ...)` | Multiplies ranges of the same shape cell by cell and adds the products; non-numeric cells count as 0. | Units multiply within each product; the sum is in the first product's unit and the other products are converted to it. | at least 1 argument | Same function |
| `SUMSQ(value1, [value2], ...)` | Sum of the squares of the values. | Square of the first value's unit; the other values are converted to it first. | at least 1 argument | Same function |
| `TAN(angle)` | Tangent of an angle in radians. | The angle is a dimensionless number of radians; the result is dimensionless. | exactly 1 argument | Same function |
| `TRUNC(value, [digits])` | Drops the fractional part, or the digits after a number of decimal places. | Same unit as the value; the number of places must be dimensionless. | 1 to 2 arguments | Same function |

### Aggregate

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `AVERAGE(value1, [value2], ...)` | Arithmetic mean of numbers. | Unit of the first value; the others are converted to it. | at least 1 argument | Same function |
| `AVERAGEIF(range, criteria, [average_range])` | Arithmetic mean of the cells that meet a criterion. | Unit of the first matching value; the others are converted to it. A criterion with a unit (5m, ">5m") compares unit-aware; a bare number compares the stored numbers. Unlike Excel, average_range must have the shape of range. | 2 to 3 arguments | Same function |
| `AVERAGEIFS(average_range, criteria_range1, criteria1, [criteria_range2, criteria2], ...)` | Arithmetic mean of the cells that meet every criterion. | Unit of the first matching value; the others are converted to it. A criterion with a unit (5m, ">5m") compares unit-aware; a bare number compares the stored numbers. | at least 3 arguments | Same function |
| `COUNT(value1, [value2], ...)` | Counts the numbers among the arguments and in ranges; TRUE and FALSE count only when given directly. | Dimensionless. | any number of arguments | Same function |
| `COUNTA(value1, [value2], ...)` | Counts cells that are not blank, plus each other argument. | Dimensionless; units of the counted values are ignored. | any number of arguments | Same function |
| `COUNTBLANK(range)` | Counts blank cells in a range; a cell holding empty text counts as blank. | Dimensionless. | exactly 1 argument | Same function |
| `COUNTIF(range, criteria)` | Counts the cells that meet a criterion. | Dimensionless. A criterion with a unit (5m, ">5m") compares unit-aware; a bare number compares the stored numbers. | exactly 2 arguments | Same function |
| `COUNTIFS(criteria_range1, criteria1, [criteria_range2, criteria2], ...)` | Counts the cells that meet every criterion. | Dimensionless. A criterion with a unit (5m, ">5m") compares unit-aware; a bare number compares the stored numbers. | at least 2 arguments | Same function |
| `MAX(value1, [value2], ...)` | Largest number. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |
| `MAXIFS(max_range, criteria_range1, criteria1, [criteria_range2, criteria2], ...)` | Largest of the cells that meet every criterion; 0 when none does. | Unit of the first matching value; the others are converted to it. A criterion with a unit (5m, ">5m") compares unit-aware; a bare number compares the stored numbers. | at least 3 arguments | Same function |
| `MIN(value1, [value2], ...)` | Smallest number. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |
| `MINIFS(min_range, criteria_range1, criteria1, [criteria_range2, criteria2], ...)` | Smallest of the cells that meet every criterion; 0 when none does. | Unit of the first matching value; the others are converted to it. A criterion with a unit (5m, ">5m") compares unit-aware; a bare number compares the stored numbers. | at least 3 arguments | Same function |
| `SUM(value1, [value2], ...)` | Adds numbers; TRUE and FALSE count as 1 and 0 when given directly, and are skipped in ranges. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |
| `SUMIF(range, criteria, [sum_range])` | Adds the cells that meet a criterion. | Unit of the first matching value; the others are converted to it. A criterion with a unit (5m, ">5m") compares unit-aware; a bare number compares the stored numbers. Unlike Excel, sum_range must have the shape of range. | 2 to 3 arguments | Same function |
| `SUMIFS(sum_range, criteria_range1, criteria1, [criteria_range2, criteria2], ...)` | Adds the cells that meet every criterion. | Unit of the first matching value; the others are converted to it. A criterion with a unit (5m, ">5m") compares unit-aware; a bare number compares the stored numbers. | at least 3 arguments | Same function |

### Statistical

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `CORREL(range1, range2)` | Pearson correlation coefficient of two ranges. | Dimensionless. Within each range, values are converted to the unit of its first paired number. | exactly 2 arguments | Same function |
| `FORECAST(x, known_ys, known_xs)` (also `FORECAST.LINEAR`) | Value of the least-squares line through the points at x. | Unit of the ys. x is converted to the unit of the xs. | exactly 3 arguments | Same function |
| `GEOMEAN(value1, [value2], ...)` | Geometric mean of positive numbers. | Unit of the first value; the others are converted to it. | at least 1 argument | Same function |
| `INTERCEPT(known_ys, known_xs)` | Where the least-squares line through the points crosses the y axis. | Unit of the ys. | exactly 2 arguments | Same function |
| `LARGE(range, k)` | The k-th largest number. | Unit of the first value; the others are converted to it. k must be dimensionless. | exactly 2 arguments | Same function |
| `MEDIAN(value1, [value2], ...)` | Middle value of the numbers. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |
| `MODE(value1, [value2], ...)` (also `MODE.SNGL`) | Most frequent number; the earliest one wins a tie, and #N/A when no number repeats. | Unit of the first value; the others are converted to it. | at least 1 argument | Same function |
| `PERCENTILE(range, k)` (also `PERCENTILE.INC`) | The k-th percentile (k from 0 to 1), interpolating between neighbours. | Unit of the first value; the others are converted to it. k is dimensionless or a percentage. | exactly 2 arguments | Same function |
| `QUARTILE(range, quart)` (also `QUARTILE.INC`) | A quartile: quart 0 is the minimum, 2 the median, 4 the maximum. | Unit of the first value; the others are converted to it. quart must be dimensionless. | exactly 2 arguments | Same function |
| `RANK(value, range, [order])` (also `RANK.EQ`) | Position of a value among the numbers, largest first unless order is non-zero; ties share a rank. | Dimensionless. The value is converted to the unit of the range's first number. | 2 to 3 arguments | Same function |
| `SLOPE(known_ys, known_xs)` | Slope of the least-squares line through the points. | Unit of the ys divided by the unit of the xs. | exactly 2 arguments | Same function |
| `SMALL(range, k)` | The k-th smallest number. | Unit of the first value; the others are converted to it. k must be dimensionless. | exactly 2 arguments | Same function |
| `STDEV(value1, value2, ...)` (also `STDEV.S`) | Sample standard deviation. | Unit of the first value; the others are converted to it. | any number of arguments | Same function |
| `STDEV.P(value1, [value2], ...)` (also `STDEVP`) | Population standard deviation. | Unit of the first value; the others are converted to it. | at least 1 argument | Same function |
| `VAR(value1, value2, ...)` (also `VAR.S`) | Sample variance. | Square of the first value's unit. | any number of arguments | Same function |
| `VAR.P(value1, [value2], ...)` (also `VARP`) | Population variance. | Square of the first value's unit. | at least 1 argument | Same function |

### Logical

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `AND(condition1, [condition2], ...)` | True when every condition is true. | A boolean (TRUE or FALSE), with no unit. Conditions are booleans or numbers (non-zero is true); in a range, booleans and numbers count and text and blanks are skipped. | at least 1 argument | Same function |
| `EQ(left, right)` | True when the two values are equal. | A boolean (TRUE or FALSE), with no unit. Numbers must share a dimension; the right is converted to the left's unit. A boolean is greater than any number or text, as in Excel. | exactly 2 arguments | Exported as the `=` operator |
| `FALSE()` | The logical value false. | A boolean, with no unit. | exactly 0 arguments | Same function |
| `GT(left, right)` | True when left is greater than right. | A boolean (TRUE or FALSE), with no unit. Numbers must share a dimension; the right is converted to the left's unit. A boolean is greater than any number or text, as in Excel. | exactly 2 arguments | Exported as the `>` operator |
| `GTE(left, right)` | True when left is greater than or equal to right. | A boolean (TRUE or FALSE), with no unit. Numbers must share a dimension; the right is converted to the left's unit. A boolean is greater than any number or text, as in Excel. | exactly 2 arguments | Exported as the `>=` operator |
| `IF(condition, value_if_true, [value_if_false])` | Returns one of two values depending on a condition; only the chosen branch is evaluated. Without value_if_false, a false condition returns FALSE. | Unit of whichever branch is returned. | 2 to 3 arguments | Same function |
| `IFERROR(value, value_if_error)` | Returns value, or value_if_error when value is any error. | Unit of whichever argument is returned. | exactly 2 arguments | Same function |
| `IFNA(value, value_if_na)` | Returns value, or value_if_na when value is the #N/A error; other errors pass through. | Unit of whichever argument is returned. | exactly 2 arguments | Same function |
| `IFS(condition1, value1, [condition2, value2], ...)` | Returns the value paired with the first true condition; #N/A when none is true. | Unit of the value that is returned. | at least 2 arguments | Same function |
| `LT(left, right)` | True when left is less than right. | A boolean (TRUE or FALSE), with no unit. Numbers must share a dimension; the right is converted to the left's unit. A boolean is greater than any number or text, as in Excel. | exactly 2 arguments | Exported as the `<` operator |
| `LTE(left, right)` | True when left is less than or equal to right. | A boolean (TRUE or FALSE), with no unit. Numbers must share a dimension; the right is converted to the left's unit. A boolean is greater than any number or text, as in Excel. | exactly 2 arguments | Exported as the `<=` operator |
| `NE(left, right)` | True when the two values differ. | A boolean (TRUE or FALSE), with no unit. Numbers must share a dimension; the right is converted to the left's unit. A boolean is greater than any number or text, as in Excel. | exactly 2 arguments | Exported as the `<>` operator |
| `NOT(condition)` | Reverses a condition. | A boolean (TRUE or FALSE), with no unit. Conditions are booleans or numbers (non-zero is true); in a range, booleans and numbers count and text and blanks are skipped. | exactly 1 argument | Same function |
| `OR(condition1, [condition2], ...)` | True when any condition is true. | A boolean (TRUE or FALSE), with no unit. Conditions are booleans or numbers (non-zero is true); in a range, booleans and numbers count and text and blanks are skipped. | at least 1 argument | Same function |
| `SWITCH(expression, value1, result1, [value2, result2], ..., [default])` | Returns the result paired with the first value equal to the expression, or the default; #N/A when nothing matches and there is no default. | Unit of the result that is returned. Values are compared after unit conversion (100cm matches 1m); a value of another dimension or type does not match. | at least 3 arguments | Same function |
| `TRUE()` | The logical value true. | A boolean, with no unit. | exactly 0 arguments | Same function |
| `XOR(condition1, [condition2], ...)` | True when an odd number of conditions are true. | A boolean (TRUE or FALSE), with no unit. Conditions are booleans or numbers (non-zero is true); in a range, booleans and numbers count and text and blanks are skipped. | at least 1 argument | Same function |

### Information

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `ISBLANK(value)` | True when the argument is a reference to a blank cell. | A boolean (TRUE or FALSE), with no unit. The argument may have any unit. | exactly 1 argument | Same function |
| `ISERR(value)` | True when the value is any error except #N/A. | A boolean (TRUE or FALSE), with no unit. The argument may have any unit. | exactly 1 argument | Same function |
| `ISERROR(value)` | True when the value is any error. | A boolean (TRUE or FALSE), with no unit. The argument may have any unit. | exactly 1 argument | Same function |
| `ISEVEN(number)` | True when the number, truncated to an integer, is even. | A boolean (TRUE or FALSE), with no unit. The argument must be a dimensionless number: whether a quantity is even depends on its unit. | exactly 1 argument | Same function |
| `ISLOGICAL(value)` | True when the value is a boolean (TRUE or FALSE). | A boolean (TRUE or FALSE), with no unit. The argument may have any unit. | exactly 1 argument | Same function |
| `ISNA(value)` | True when the value is the #N/A error. | A boolean (TRUE or FALSE), with no unit. The argument may have any unit. | exactly 1 argument | Same function |
| `ISNUMBER(value)` | True when the value is a number (with or without a unit); TRUE and FALSE are not numbers. | A boolean (TRUE or FALSE), with no unit. The argument may have any unit. | exactly 1 argument | Same function |
| `ISODD(number)` | True when the number, truncated to an integer, is odd. | A boolean (TRUE or FALSE), with no unit. The argument must be a dimensionless number: whether a quantity is even depends on its unit. | exactly 1 argument | Same function |
| `ISTEXT(value)` | True when the value is text. | A boolean (TRUE or FALSE), with no unit. The argument may have any unit. | exactly 1 argument | Same function |
| `N(value)` | Converts a value to a number: a number stays as it is, TRUE is 1 and FALSE 0, text and blank cells become 0. | Same unit as the argument; dimensionless for booleans, text and blanks. | exactly 1 argument | Same function |
| `NA()` | Returns the #N/A error, marking a value as not available. | None: the result is always an error. | exactly 0 arguments | Same function |

### Text

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `CHAR(number)` | Returns the character with the given code (1 to 255). | Text. The code must be a dimensionless whole number. | exactly 1 argument | Same function |
| `CODE(text)` | Returns the code point of the first character of a text. | Dimensionless code. A number is read as displayed, so CODE(5m) is the code of "5". | exactly 1 argument | Same function |
| `CONCAT(text1, [text2], ...)` | Joins values and the cells of ranges (row by row) into one text. | Text. A numeric argument is read as displayed, with its unit (5 m reads "5 m"). | at least 1 argument | Same function |
| `CONCATENATE(text1, [text2], ...)` | Joins single values into one text. | Text. A numeric argument is read as displayed, with its unit (5 m reads "5 m"). | at least 1 argument | Same function |
| `EXACT(text1, text2)` | True when two texts are identical, including case. | A boolean (TRUE or FALSE), with no unit. Numbers are compared as displayed, unit included; TRUE and FALSE as the texts TRUE and FALSE. | exactly 2 arguments | Same function |
| `FIND(find_text, within_text, [start_num])` | Returns the position of one text inside another (case-sensitive, no wildcards). | Dimensionless position (1-based, counted in characters). The start position must be a dimensionless whole number. | 2 to 3 arguments | Same function |
| `LEFT(text, [num_chars])` | Returns the first characters of a text (one by default). | Text. Counts and positions must be dimensionless whole numbers; a numeric text argument is read with its unit. | 1 to 2 arguments | Same function |
| `LEN(text)` | Returns the number of characters in a text. | Dimensionless count. A number is measured as displayed, unit included (LEN(5m) is 3). | exactly 1 argument | Same function |
| `LOWER(text)` | Converts a text to lower case. | Text. A numeric argument is read as displayed, with its unit (5 m reads "5 m"). | exactly 1 argument | Same function |
| `MID(text, start_num, num_chars)` | Returns characters from the middle of a text, starting at a 1-based position. | Text. Counts and positions must be dimensionless whole numbers; a numeric text argument is read with its unit. | exactly 3 arguments | Same function |
| `PROPER(text)` | Capitalises the first letter of each word and lower-cases the rest. | Text. A numeric argument is read as displayed, with its unit (5 m reads "5 m"). | exactly 1 argument | Same function |
| `REPLACE(old_text, start_num, num_chars, new_text)` | Replaces num_chars characters starting at a 1-based position with new_text. | Text. Counts and positions must be dimensionless whole numbers; a numeric text argument is read with its unit. | exactly 4 arguments | Same function |
| `REPT(text, number_times)` | Repeats a text a number of times (at most 32,767 characters in total). | Text. Counts and positions must be dimensionless whole numbers; a numeric text argument is read with its unit. | exactly 2 arguments | Same function |
| `RIGHT(text, [num_chars])` | Returns the last characters of a text (one by default). | Text. Counts and positions must be dimensionless whole numbers; a numeric text argument is read with its unit. | 1 to 2 arguments | Same function |
| `SEARCH(find_text, within_text, [start_num])` | Returns the position of one text inside another, ignoring case; * and ? are wildcards and ~ escapes them. | Dimensionless position (1-based, counted in characters). The start position must be a dimensionless whole number. | 2 to 3 arguments | Same function |
| `SUBSTITUTE(text, old_text, new_text, [instance_num])` | Replaces occurrences of old_text with new_text (case-sensitive), all of them or only the given one. | Text. instance_num must be a dimensionless whole number; numeric text arguments are read with their unit. | 3 to 4 arguments | Same function |
| `T(value)` | Returns the value when it is text, and empty text otherwise. | Text. A number gives empty text whatever its unit. | exactly 1 argument | Same function |
| `TEXT(value, format_text)` | Formats a number as text with an Excel format code such as "#,##0.00", "0.0%", "0.00E+00" or "yyyy-mm-dd". | Text. Only the number is formatted and the unit is dropped; value & " " & UNIT(value) re-attaches it. Date codes read the number as an Excel serial day. | exactly 2 arguments | Same function |
| `TEXTJOIN(delimiter, ignore_empty, text1, [text2], ...)` | Joins values and range cells with a delimiter, optionally skipping empty ones. | Text. Joined numbers are read as displayed, with their unit; ignore_empty is a condition (non-zero is true). | at least 3 arguments | Same function |
| `TRIM(text)` | Removes leading and trailing spaces and collapses inner runs of spaces to one. | Text. A numeric argument is read as displayed, with its unit (5 m reads "5 m"). | exactly 1 argument | Same function |
| `UPPER(text)` | Converts a text to upper case. | Text. A numeric argument is read as displayed, with its unit (5 m reads "5 m"). | exactly 1 argument | Same function |
| `VALUE(text)` | Converts text to a number, reading a unit when the text has one ("5 m", "$15", "15%", "50 mi/hr"). | The unit written in the text; dimensionless when there is none. "15%" is 0.15 with the percent unit. A numeric argument is returned unchanged, unit included. | exactly 1 argument | Same function |

### Lookup

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `CHOOSE(index, value1, [value2], ...)` | Returns the value at a position in the argument list, counted from 1; only that value is evaluated. | Unit of the value that is returned; the index must be dimensionless. | at least 2 arguments | Same function |
| `COLUMN(reference)` | Column number of a cell reference (of the top-left cell for a range; A is 1). The reference is required: the form without arguments is not supported. | Dimensionless (a position or a count). | 0 to 1 arguments | Same function |
| `COLUMNS(range)` | Number of columns in a range. | Dimensionless (a position or a count). | exactly 1 argument | Same function |
| `HLOOKUP(lookup_value, table, row_index, [range_lookup])` | Finds a value in the first row of a table and returns the cell in the same column of another row. range_lookup is TRUE by default (the largest value not above lookup_value, in a sorted row); FALSE asks for an exact match, where text may use the wildcards * and ?. | Unit of the cell that is returned. The lookup value is matched after unit conversion (1km finds 1000 m); cells of another dimension never match. | 3 to 4 arguments | Same function |
| `INDEX(range, row_num, [col_num])` | The cell at a row and column of a range, counted from 1. For a single row or column one index is enough and runs along it. | Unit of the cell that is returned; the indexes must be dimensionless. | 2 to 3 arguments | Same function |
| `MATCH(lookup_value, range, [match_type])` | Position of a value in one row or column. match_type: 1 (default) the largest value not above lookup_value in ascending data, 0 an exact match (text may use the wildcards * and ?), -1 the smallest value not below it in descending data. | Dimensionless (a position). The lookup value is matched after unit conversion; cells of another dimension never match. | 2 to 3 arguments | Same function |
| `ROW(reference)` | Row number of a cell reference (of the top-left cell for a range). The reference is required: the form without arguments is not supported. | Dimensionless (a position or a count). | 0 to 1 arguments | Same function |
| `ROWS(range)` | Number of rows in a range. | Dimensionless (a position or a count). | exactly 1 argument | Same function |
| `VLOOKUP(lookup_value, table, col_index, [range_lookup])` | Finds a value in the first column of a table and returns the cell in the same row of another column. range_lookup is TRUE by default (the largest value not above lookup_value, in a sorted column); FALSE asks for an exact match, where text may use the wildcards * and ?. | Unit of the cell that is returned. The lookup value is matched after unit conversion (1km finds 1000 m); cells of another dimension never match. | 3 to 4 arguments | Same function |
| `XLOOKUP(lookup_value, lookup_range, return_range, [if_not_found], [match_mode], [search_mode])` | Finds a value in one row or column and returns the cell at the same position of another. match_mode: 0 exact (default), -1 exact or next smaller, 1 exact or next larger, 2 wildcard. search_mode: 1 first to last (default), -1 last to first. | Unit of the cell that is returned, or of if_not_found. The lookup value is matched after unit conversion (1km finds 1000 m); cells of another dimension never match. | 3 to 6 arguments | Same function |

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
| `DATE(year, month, day)` | Serial number of a date; months and days outside their normal range roll over. | Dimensionless serial day number, shown as a date. Year, month and day must be dimensionless. | exactly 3 arguments | Same function |
| `DATEDIF(start_date, end_date, unit)` | Difference between two dates in complete years ("Y"), months ("M") or days ("D"), or the remainder in days ("MD", "YD") or months ("YM"). | A time unit matching the request: year for "Y", month for "M" and "YM", day for "D", "MD" and "YD"; Excel returns a bare number. | exactly 3 arguments | Same function |
| `DAY(date)` | Day of the month of a date, 1 to 31. | Dimensionless. The date is a dimensionless serial number or ISO date text. | exactly 1 argument | Same function |
| `DAYS(end_date, start_date)` | Number of whole days from the start date to the end date. | Days (the day time unit), so the result converts to weeks or hours; Excel returns a bare number. Dates are dimensionless serial numbers or ISO date text. | exactly 2 arguments | Same function |
| `EDATE(start_date, months)` | The date a number of months after (or before) a date, kept within the month's last day. | Dimensionless serial day number, shown as a date. Months must be dimensionless. | exactly 2 arguments | Same function |
| `EOMONTH(start_date, months)` | The last day of the month a number of months after (or before) a date. | Dimensionless serial day number, shown as a date. Months must be dimensionless. | exactly 2 arguments | Same function |
| `HOUR(time)` | Hour of a time, 0 to 23. | Dimensionless. The time is a dimensionless serial number or ISO date-time text. | exactly 1 argument | Same function |
| `MINUTE(time)` | Minute of a time, 0 to 59. | Dimensionless. The time is a dimensionless serial number or ISO date-time text. | exactly 1 argument | Same function |
| `MONTH(date)` | Month of a date, 1 to 12. | Dimensionless. The date is a dimensionless serial number or ISO date text. | exactly 1 argument | Same function |
| `NOW()` | Serial number of the current date and time. | Dimensionless serial day number; the fraction is the time of day. Shown as a date and time. | exactly 0 arguments | Same function |
| `SECOND(time)` | Second of a time, 0 to 59. | Dimensionless. The time is a dimensionless serial number or ISO date-time text. | exactly 1 argument | Same function |
| `TIME(hour, minute, second)` | Fraction of a day for a time; values past 24 hours wrap around. | Dimensionless fraction of a day, shown as a time (hh:mm:ss). Hour, minute and second must be dimensionless. | exactly 3 arguments | Same function |
| `TODAY()` | Serial number of the current date. | Dimensionless serial day number, shown as a date (yyyy-mm-dd). | exactly 0 arguments | Same function |
| `WEEKDAY(date, [return_type])` | Day of the week as a number; return_type 1 counts Sunday as 1, 2 counts Monday as 1, 3 counts Monday as 0. | Dimensionless. The date is a dimensionless serial number or ISO date text; return_type is dimensionless. | 1 to 2 arguments | Same function |
| `YEAR(date)` | Year of a date. | Dimensionless. The date is a dimensionless serial number or ISO date text. | exactly 1 argument | Same function |

### Units

| Function | Description | Units | Arguments | Excel export |
| --- | --- | --- | --- | --- |
| `CONVERT(value, target_unit)` | Converts a value to another unit of the same dimension. The target is written as a unit literal (1km) or a cell reference. | The target unit. | exactly 2 arguments | Rewritten by the exporter |
| `MAGNITUDE(value)` | Returns the bare number of a value, with its unit removed and no conversion. | Dimensionless, whatever the argument's unit. | exactly 1 argument | Exported as its value |
| `PERCENT(value)` | Marks a fraction as a percentage (0.15 displays as 15%). | Percent (%). | exactly 1 argument | Rewritten by the exporter |
| `UNIT(value)` | Returns the unit of a number as text (empty text when it has no unit). | Text; the argument may have any unit. | exactly 1 argument | Exported as its value |

