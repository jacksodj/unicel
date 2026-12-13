// JSON serialization for workbook files (.usheet format)

use crate::core::cell::{Cell, CellValue, NumberFormat};
use crate::core::settings::UnitPreferences;
use crate::core::table::{CellAddr, Sheet};
use crate::core::units::{parse_unit_lenient, Unit, UnitLibrary};
use crate::core::workbook::{DisplayPreference, Workbook, WorkbookSettings};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SerializationError {
    #[error("JSON serialization error: {0}")]
    JsonError(#[from] serde_json::Error),

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error(
        "Unsupported file format version {actual}: this version of Unicel reads format {expected}"
    )]
    InvalidVersion { expected: String, actual: String },

    #[error("Workbook construction error: {0}")]
    WorkbookError(String),
}

/// File format version written by this build (`major.minor`).
///
/// - 1.0: the original format.
/// - 1.1: a cell value may be a boolean (`{"type": "Boolean", "value":
///   true}`), and a cell may carry a number `format` (`"date"`,
///   `"datetime"`, `"time"`; absent means General). Everything 1.0 wrote
///   reads the same.
const FORMAT_VERSION: &str = "1.1";
/// Files with this major version can be read; a different major cannot.
const FORMAT_MAJOR: u32 = 1;
/// The newest minor version this build knows. A file with a newer minor
/// still loads, with a [`LoadWarning`]: it may hold data this build ignores.
const FORMAT_MINOR: u32 = 1;

/// Something in a file that could not be loaded as written.
///
/// Loading carries on past these (the rest of the file is still useful),
/// but the user should be told, because saving the workbook again makes the
/// loss permanent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoadWarning {
    /// The sheet concerned, if any (its name as written in the file).
    pub sheet: Option<String>,
    /// The cell concerned, if any (its address as written in the file).
    pub cell: Option<String>,
    /// What was skipped or changed, and why.
    pub message: String,
}

impl LoadWarning {
    fn workbook(message: impl Into<String>) -> Self {
        Self {
            sheet: None,
            cell: None,
            message: message.into(),
        }
    }

    fn sheet(sheet: &str, message: impl Into<String>) -> Self {
        Self {
            sheet: Some(sheet.to_string()),
            cell: None,
            message: message.into(),
        }
    }

    fn cell(sheet: &str, cell: &str, message: impl Into<String>) -> Self {
        Self {
            sheet: Some(sheet.to_string()),
            cell: Some(cell.to_string()),
            message: message.into(),
        }
    }
}

impl fmt::Display for LoadWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.sheet, &self.cell) {
            (Some(sheet), Some(cell)) => write!(f, "{}!{}: {}", sheet, cell, self.message),
            (Some(sheet), None) => write!(f, "{}: {}", sheet, self.message),
            _ => write!(f, "{}", self.message),
        }
    }
}

/// Check a file's format version.
///
/// The version is `major.minor` (a missing minor reads as 0). A different
/// major is an error; the same major with a newer minor than this build
/// knows gives a warning.
pub fn check_format_version(version: &str) -> Result<Option<LoadWarning>, SerializationError> {
    let invalid = || SerializationError::InvalidVersion {
        expected: format!("{}.x", FORMAT_MAJOR),
        actual: version.to_string(),
    };
    let mut parts = version.trim().splitn(2, '.');
    let major: u32 = parts
        .next()
        .and_then(|p| p.parse().ok())
        .ok_or_else(invalid)?;
    let minor: u32 = match parts.next() {
        None => 0,
        Some(p) => p.parse().map_err(|_| invalid())?,
    };
    if major != FORMAT_MAJOR {
        return Err(invalid());
    }
    if minor > FORMAT_MINOR {
        return Ok(Some(LoadWarning::workbook(format!(
            "The file uses format version {}, newer than this version of Unicel ({}). \
             Anything the newer format adds is ignored, and is lost if the file is saved.",
            version, FORMAT_VERSION
        ))));
    }
    Ok(None)
}

/// Serializable workbook format
#[derive(Debug, Serialize, Deserialize)]
pub struct WorkbookFile {
    /// Format version for compatibility checking
    version: String,

    /// Metadata about the file
    metadata: FileMetadata,

    /// Workbook data
    workbook: WorkbookData,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FileMetadata {
    /// When the file was created
    created_at: String,

    /// When the file was last modified
    modified_at: String,

    /// Application version that created the file
    app_version: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct WorkbookData {
    /// Workbook name
    name: String,

    /// Settings
    settings: WorkbookSettingsData,

    /// Sheets
    sheets: Vec<SheetData>,

    /// Active sheet index
    active_sheet: usize,

    /// Named ranges (name -> (sheet_index, cell_address))
    #[serde(default)]
    named_ranges: HashMap<String, NamedRangeData>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NamedRangeData {
    sheet_index: usize,
    cell_address: String,
}

/// The workbook's settings as stored.
///
/// `unit_preferences` was added in format 1.0 without a version bump: it is
/// optional on read (a file without it, or with only some of its fields,
/// gets the defaults for what is missing) and always written.
#[derive(Debug, Serialize, Deserialize)]
pub struct WorkbookSettingsData {
    display_preference: String, // "AsEntered", "Metric", "Imperial"
    auto_recalculate: bool,
    show_warnings: bool,
    #[serde(default)]
    unit_preferences: UnitPreferences,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SheetData {
    /// Sheet name
    name: String,

    /// Cells (sparse storage)
    cells: HashMap<String, CellData>,

    /// Column widths (column -> width in pixels)
    #[serde(default)]
    column_widths: HashMap<String, f64>,

    /// Row heights (row -> height in pixels)
    #[serde(default)]
    row_heights: HashMap<usize, f64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CellData {
    /// Cell value
    value: CellValueData,

    /// Storage unit (canonical form)
    storage_unit: String,

    /// Display unit (if different from storage)
    display_unit: Option<String>,

    /// Formula (if present)
    formula: Option<String>,

    /// Warning message (if any)
    warning: Option<String>,

    /// How the number is shown (format 1.1): `date`, `datetime` or `time`.
    /// Absent for General, so files without dates are written as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    format: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CellValueData {
    Empty,
    Number {
        value: f64,
    },
    Text {
        text: String,
    },
    Error {
        message: String,
    },
    /// `TRUE` or `FALSE` (format 1.1).
    Boolean {
        value: bool,
    },
}

impl WorkbookFile {
    /// Create a new workbook file from a workbook
    pub fn from_workbook(workbook: &Workbook) -> Self {
        let now = chrono::Utc::now().to_rfc3339();
        let created_at = workbook
            .created_at()
            .map(str::to_string)
            .unwrap_or_else(|| now.clone());

        Self {
            version: FORMAT_VERSION.to_string(),
            metadata: FileMetadata {
                created_at,
                modified_at: now,
                app_version: env!("CARGO_PKG_VERSION").to_string(),
            },
            workbook: WorkbookData::from_workbook(workbook),
        }
    }

    /// Convert to JSON string
    pub fn to_json(&self) -> Result<String, SerializationError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Parse from JSON string
    pub fn from_json(json: &str) -> Result<Self, SerializationError> {
        Ok(serde_json::from_str(json)?)
    }

    /// The file format version this file was read with or will be written as.
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Save to file, atomically: the JSON is written to a temporary file in
    /// the same directory, flushed to disk, then renamed over `path`. A
    /// failure part-way leaves the previous file untouched.
    pub fn save_to_file(&self, path: &Path) -> Result<(), SerializationError> {
        let json = self.to_json()?;
        write_atomically(path, json.as_bytes())?;
        Ok(())
    }

    /// Load from file. Fails on a file format with a different major
    /// version (see [`check_format_version`]).
    pub fn load_from_file(path: &Path) -> Result<Self, SerializationError> {
        let json = std::fs::read_to_string(path)?;
        let file = Self::from_json(&json)?;
        check_format_version(&file.version)?;
        Ok(file)
    }

    /// Convert back to a Workbook, discarding load warnings. Prefer
    /// [`WorkbookFile::to_workbook_with_warnings`] where a user can be told.
    pub fn to_workbook(&self) -> Result<Workbook, SerializationError> {
        Ok(self.to_workbook_with_warnings()?.0)
    }

    /// Convert back to a Workbook, with a warning for everything in the file
    /// that could not be loaded as written.
    ///
    /// Cells with an unreadable address are skipped. A formula that does not
    /// parse or that is circular is kept, as its formula text, with an error
    /// value. Named ranges are restored before dependencies are registered,
    /// so formulas that use a name update when the named cell changes, and
    /// every sheet is recalculated. The workbook comes back clean (not
    /// dirty).
    pub fn to_workbook_with_warnings(
        &self,
    ) -> Result<(Workbook, Vec<LoadWarning>), SerializationError> {
        let mut warnings = Vec::new();
        warnings.extend(check_format_version(&self.version)?);
        let mut workbook = self.workbook.to_workbook(&mut warnings)?;
        let created_at = Some(self.metadata.created_at.clone()).filter(|c| !c.is_empty());
        workbook.set_created_at(created_at);
        workbook.mark_clean();
        Ok((workbook, warnings))
    }
}

/// Replace the file at `path` with `contents` so that a crash or error
/// part-way never leaves a truncated file: write a temporary file in the
/// same directory, `sync_all` it, then rename it over the target
/// (`std::fs::rename` replaces an existing file on Unix and on Windows).
/// If `path` is a symbolic link, the file it points to is replaced.
fn write_atomically(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let target: PathBuf = match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    let dir = match target.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "workbook".to_string());

    // Find a temporary name nobody else is using.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut attempt = 0u32;
    let (temp_path, mut temp_file) = loop {
        let candidate = dir.join(format!(
            ".{}.{}-{}-{}.tmp",
            file_name,
            std::process::id(),
            stamp,
            attempt
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (candidate, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && attempt < 100 => {
                attempt += 1;
            }
            Err(e) => return Err(e),
        }
    };

    let result = (|| {
        temp_file.write_all(contents)?;
        temp_file.flush()?;
        temp_file.sync_all()?;
        drop(temp_file);
        // Keep the permissions of the file being replaced.
        if let Ok(meta) = std::fs::metadata(&target) {
            let _ = std::fs::set_permissions(&temp_path, meta.permissions());
        }
        std::fs::rename(&temp_path, &target)
    })();

    match result {
        Ok(()) => {
            // Make the rename itself durable where the platform allows it.
            #[cfg(unix)]
            if let Ok(dir_handle) = std::fs::File::open(&dir) {
                let _ = dir_handle.sync_all();
            }
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temp_path);
            Err(e)
        }
    }
}

impl WorkbookData {
    fn from_workbook(workbook: &Workbook) -> Self {
        let sheets: Vec<SheetData> = (0..workbook.sheet_count())
            .filter_map(|i| workbook.get_sheet(i))
            .map(SheetData::from_sheet)
            .collect();

        // Serialize named ranges
        let named_ranges: HashMap<String, NamedRangeData> = workbook
            .list_named_ranges()
            .into_iter()
            .map(|(name, sheet_index, addr)| {
                (
                    name,
                    NamedRangeData {
                        sheet_index,
                        cell_address: addr.to_string(),
                    },
                )
            })
            .collect();

        Self {
            name: workbook.name().to_string(),
            settings: WorkbookSettingsData::from_settings(workbook.settings()),
            sheets,
            active_sheet: workbook.active_sheet_index(),
            named_ranges,
        }
    }

    fn to_workbook(&self, warnings: &mut Vec<LoadWarning>) -> Result<Workbook, SerializationError> {
        let mut workbook = Workbook::new(&self.name);

        if self.sheets.is_empty() {
            warnings.push(LoadWarning::workbook(
                "The file has no sheets; an empty sheet was added.",
            ));
        }

        for (i, sheet_data) in self.sheets.iter().enumerate() {
            let file_name = sheet_data.name.as_str();
            let idx = if i == 0 {
                // The new workbook's one sheet becomes the first sheet.
                workbook
                    .rename_sheet(0, file_name)
                    .map_err(|e| SerializationError::WorkbookError(e.to_string()))?;
                0
            } else {
                let name = unique_sheet_name(&workbook, file_name);
                if name != file_name {
                    warnings.push(LoadWarning::sheet(
                        file_name,
                        format!(
                            "Another sheet already has this name (names ignore case); \
                             this sheet was renamed to \"{}\".",
                            name
                        ),
                    ));
                }
                workbook
                    .add_sheet_with_name(name)
                    .map_err(|e| SerializationError::WorkbookError(e.to_string()))?
            };

            let Some(wb_sheet) = workbook.get_sheet_mut(idx) else {
                continue;
            };

            // Sorted so warnings come out in a stable order.
            let mut cells: Vec<(&String, &CellData)> = sheet_data.cells.iter().collect();
            cells.sort_by(|a, b| a.0.cmp(b.0));
            for (addr_str, cell_data) in cells {
                let addr = match CellAddr::from_string(addr_str) {
                    Ok(addr) if addr.row > 0 => addr,
                    _ => {
                        warnings.push(LoadWarning::cell(
                            file_name,
                            addr_str,
                            "Not a valid cell address; the cell was skipped.",
                        ));
                        continue;
                    }
                };
                if wb_sheet.get(&addr).is_some() {
                    warnings.push(LoadWarning::cell(
                        file_name,
                        addr_str,
                        format!(
                            "Another entry in the file is also cell {}; this one was skipped.",
                            addr
                        ),
                    ));
                    continue;
                }
                match cell_data.to_cell() {
                    Ok(cell) => wb_sheet.set_deferred(addr, cell),
                    Err(e) => warnings.push(LoadWarning::cell(
                        file_name,
                        addr_str,
                        format!("The cell could not be read ({}); it was skipped.", e),
                    )),
                }
            }

            // Restore column widths
            for (col, width) in &sheet_data.column_widths {
                wb_sheet.set_column_width(col.to_string(), *width);
            }

            // Restore row heights
            for (row, height) in &sheet_data.row_heights {
                wb_sheet.set_row_height(*row, *height);
            }
        }

        // Set active sheet
        if workbook.set_active_sheet(self.active_sheet).is_err() {
            warnings.push(LoadWarning::workbook(format!(
                "The active sheet index {} does not exist; the first sheet is active.",
                self.active_sheet
            )));
        }

        // Apply settings
        let display_preference = self.settings.to_display_preference();
        if display_preference.is_none() {
            warnings.push(LoadWarning::workbook(format!(
                "Unknown display preference \"{}\"; using As Entered.",
                self.settings.display_preference
            )));
        }
        workbook.set_display_preference(display_preference.unwrap_or_default());
        workbook.settings_mut().auto_recalculate = self.settings.auto_recalculate;
        workbook.settings_mut().show_warnings = self.settings.show_warnings;
        // Formulas convert currencies at these rates; the recalculation at
        // the end of loading uses them.
        if let Err(e) = workbook.restore_unit_preferences(self.settings.unit_preferences.clone()) {
            warnings.push(LoadWarning::workbook(format!(
                "The unit preferences could not be used ({}); the defaults apply.",
                e
            )));
        }

        // Restore named ranges before registering dependencies, so formulas
        // that use a name depend on the named cell.
        let mut names: Vec<(&String, &NamedRangeData)> = self.named_ranges.iter().collect();
        names.sort_by(|a, b| a.0.cmp(b.0));
        for (name, range_data) in names {
            let skipped = |reason: String| {
                LoadWarning::workbook(format!("Named range \"{}\" was skipped: {}", name, reason))
            };
            let addr = match CellAddr::from_string(&range_data.cell_address) {
                Ok(addr) if addr.row > 0 => addr,
                _ => {
                    warnings.push(skipped(format!(
                        "\"{}\" is not a valid cell address.",
                        range_data.cell_address
                    )));
                    continue;
                }
            };
            if let Err(e) = workbook.restore_named_range(name, range_data.sheet_index, addr) {
                warnings.push(skipped(e.to_string()));
            }
        }

        let sheet_names = workbook.sheet_names();
        for (sheet, addr, error) in workbook.rebuild_dependencies() {
            let sheet_name = self
                .sheets
                .get(sheet)
                .map(|s| s.name.as_str())
                .unwrap_or_else(|| sheet_names[sheet].as_str());
            let what = match error {
                crate::core::table::SheetError::CircularReference(_) => {
                    "The formula refers to itself (a circular reference)".to_string()
                }
                other => format!("The formula could not be read ({})", other),
            };
            warnings.push(LoadWarning::cell(
                sheet_name,
                &addr.to_string(),
                format!("{}; it was kept and shows an error.", what),
            ));
        }
        workbook
            .recalculate_all()
            .map_err(|e| SerializationError::WorkbookError(e.to_string()))?;

        workbook.mark_clean();

        Ok(workbook)
    }
}

/// `name`, or `name (2)`, `name (3)`, ... if a sheet already has that name.
fn unique_sheet_name(workbook: &Workbook, name: &str) -> String {
    if !workbook.is_sheet_name_taken(name, None) {
        return name.to_string();
    }
    (2..)
        .map(|n| format!("{} ({})", name, n))
        .find(|candidate| !workbook.is_sheet_name_taken(candidate, None))
        .unwrap_or_else(|| name.to_string())
}

impl WorkbookSettingsData {
    fn from_settings(settings: &WorkbookSettings) -> Self {
        Self {
            display_preference: settings.display_preference.name().to_string(),
            auto_recalculate: settings.auto_recalculate,
            show_warnings: settings.show_warnings,
            unit_preferences: settings.unit_preferences.clone(),
        }
    }

    fn to_display_preference(&self) -> Option<DisplayPreference> {
        DisplayPreference::from_name(&self.display_preference)
    }
}

impl SheetData {
    fn from_sheet(sheet: &Sheet) -> Self {
        let cells: HashMap<String, CellData> = sheet
            .cell_addresses()
            .into_iter()
            .filter_map(|addr| {
                sheet
                    .get(&addr)
                    .map(|cell| (addr.to_string(), CellData::from_cell(cell)))
            })
            .collect();

        Self {
            name: sheet.name().to_string(),
            cells,
            column_widths: sheet.get_all_column_widths().clone(),
            row_heights: sheet.get_all_row_heights().clone(),
        }
    }
}

impl CellData {
    fn from_cell(cell: &Cell) -> Self {
        Self {
            value: CellValueData::from_cell_value(cell.value()),
            storage_unit: cell.storage_unit().canonical().to_string(),
            display_unit: cell
                .display_unit()
                .canonical()
                .ne(cell.storage_unit().canonical())
                .then(|| cell.display_unit().canonical().to_string()),
            formula: cell.formula().map(|s| s.to_string()),
            warning: cell.warning().map(|s| s.to_string()),
            format: (!cell.format().is_general()).then(|| cell.format().name().to_string()),
        }
    }

    fn to_cell(&self) -> Result<Cell, SerializationError> {
        // Parse unit from canonical form
        let unit = parse_unit_from_canonical(&self.storage_unit);

        let mut cell = match &self.value {
            CellValueData::Empty => Cell::empty(),
            CellValueData::Number { value } => Cell::new(*value, unit.clone()),
            CellValueData::Text { text } => Cell::with_text(text.clone()),
            CellValueData::Boolean { value } => Cell::with_boolean(*value),
            CellValueData::Error { message } => {
                let mut c = Cell::empty();
                c.set_value(CellValue::Error(message.clone()));
                c
            }
        };

        // Set formula if present
        if let Some(formula) = &self.formula {
            cell = Cell::with_formula(formula.clone());
            // Set the evaluated value
            if let CellValueData::Number { value } = &self.value {
                cell.set_value(CellValue::Number(*value));
                cell.set_storage_unit(unit.clone());
            }
        }

        // Set display unit if different
        if let Some(display_unit_str) = &self.display_unit {
            let display_unit = parse_unit_from_canonical(display_unit_str);
            cell.set_display_unit(Some(display_unit));
        }

        // Set warning
        if let Some(warning) = &self.warning {
            cell.set_warning(Some(warning.clone()));
        }

        // A format this build does not know (from a newer file, which
        // loads with a warning) shows the number as General.
        if let Some(format) = self.format.as_deref().and_then(NumberFormat::from_name) {
            cell.set_format(format);
        }

        Ok(cell)
    }
}

impl CellValueData {
    fn from_cell_value(value: &CellValue) -> Self {
        match value {
            CellValue::Empty => Self::Empty,
            CellValue::Number(n) => Self::Number { value: *n },
            CellValue::Text(t) => Self::Text { text: t.clone() },
            CellValue::Error(e) => Self::Error { message: e.clone() },
            CellValue::Boolean(b) => Self::Boolean { value: *b },
        }
    }
}

/// The unit a stored unit text stands for.
///
/// Uses the engine's one unit parser, in its lenient mode, so a unit read
/// from a file is the same unit as one typed into a cell: exponents and
/// several terms are understood, and an unknown symbol is a custom unit.
fn parse_unit_from_canonical(canonical: &str) -> Unit {
    static LIBRARY: std::sync::OnceLock<UnitLibrary> = std::sync::OnceLock::new();
    if canonical.is_empty() {
        return Unit::dimensionless();
    }
    parse_unit_lenient(canonical, LIBRARY.get_or_init(UnitLibrary::new))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::units::BaseDimension;

    #[test]
    fn test_serialize_empty_workbook() {
        let workbook = Workbook::new("Test Workbook");
        let file = WorkbookFile::from_workbook(&workbook);

        assert_eq!(file.version, FORMAT_VERSION);
        assert_eq!(file.workbook.name, "Test Workbook");
        assert_eq!(file.workbook.sheets.len(), 1);
    }

    #[test]
    fn test_serialize_deserialize_workbook() {
        let mut workbook = Workbook::new("Test");

        // Add a cell
        let addr = CellAddr::new("A", 1);
        let cell = Cell::new(100.0, Unit::simple("m", BaseDimension::Length));
        workbook.active_sheet_mut().set(addr, cell).unwrap();

        // Serialize
        let file = WorkbookFile::from_workbook(&workbook);
        let json = file.to_json().unwrap();

        // Deserialize
        let file2 = WorkbookFile::from_json(&json).unwrap();
        let workbook2 = file2.to_workbook().unwrap();

        // Verify
        assert_eq!(workbook2.name(), "Test");
        assert_eq!(workbook2.sheet_count(), 1);

        let addr = CellAddr::new("A", 1);
        let cell = workbook2.active_sheet().get(&addr).unwrap();
        assert_eq!(cell.as_number(), Some(100.0));
        assert_eq!(cell.storage_unit().canonical(), "m");
    }

    #[test]
    fn test_round_trip_with_formula() {
        let mut workbook = Workbook::new("Test");

        // Add cells
        workbook
            .active_sheet_mut()
            .set(
                CellAddr::new("A", 1),
                Cell::new(10.0, Unit::simple("m", BaseDimension::Length)),
            )
            .unwrap();

        workbook
            .active_sheet_mut()
            .set(CellAddr::new("A", 2), Cell::with_formula("=A1 * 2"))
            .unwrap();

        // Round trip
        let file = WorkbookFile::from_workbook(&workbook);
        let json = file.to_json().unwrap();
        let file2 = WorkbookFile::from_json(&json).unwrap();
        let workbook2 = file2.to_workbook().unwrap();

        // Verify formula
        let cell = workbook2
            .active_sheet()
            .get(&CellAddr::new("A", 2))
            .unwrap();
        assert!(cell.is_formula());
        assert_eq!(cell.formula(), Some("=A1 * 2"));
    }

    #[test]
    fn test_multiple_sheets() {
        let mut workbook = Workbook::new("Multi-Sheet");
        workbook.add_sheet_with_name("Sheet2").unwrap();
        workbook.add_sheet_with_name("Sheet3").unwrap();

        // Round trip
        let file = WorkbookFile::from_workbook(&workbook);
        let json = file.to_json().unwrap();
        let file2 = WorkbookFile::from_json(&json).unwrap();
        let workbook2 = file2.to_workbook().unwrap();

        assert_eq!(workbook2.sheet_count(), 3);
        assert_eq!(workbook2.get_sheet(0).unwrap().name(), "Sheet1");
        assert_eq!(workbook2.get_sheet(1).unwrap().name(), "Sheet2");
        assert_eq!(workbook2.get_sheet(2).unwrap().name(), "Sheet3");
    }

    #[test]
    fn test_named_ranges_serialization() {
        let mut workbook = Workbook::new("Test");

        // Add some cells
        workbook
            .active_sheet_mut()
            .set(
                CellAddr::new("A", 1),
                Cell::new(100.0, Unit::simple("USD", BaseDimension::Currency)),
            )
            .unwrap();

        workbook
            .active_sheet_mut()
            .set(
                CellAddr::new("B", 1),
                Cell::new(0.15, Unit::dimensionless()),
            )
            .unwrap();

        // Add named ranges
        workbook
            .set_named_range("revenue", 0, CellAddr::new("A", 1))
            .unwrap();
        workbook
            .set_named_range("tax_rate", 0, CellAddr::new("B", 1))
            .unwrap();

        // Serialize
        let file = WorkbookFile::from_workbook(&workbook);
        let json = file.to_json().unwrap();

        // Verify JSON contains named ranges
        assert!(json.contains("named_ranges"));
        assert!(json.contains("revenue"));
        assert!(json.contains("tax_rate"));

        // Deserialize
        let file2 = WorkbookFile::from_json(&json).unwrap();
        let workbook2 = file2.to_workbook().unwrap();

        // Verify named ranges are restored
        let ranges = workbook2.list_named_ranges();
        assert_eq!(ranges.len(), 2);

        let revenue_range = workbook2.get_named_range("revenue");
        assert!(revenue_range.is_some());
        let (sheet_idx, addr) = revenue_range.unwrap();
        assert_eq!(sheet_idx, 0);
        assert_eq!(addr.to_string(), "A1");

        let tax_rate_range = workbook2.get_named_range("tax_rate");
        assert!(tax_rate_range.is_some());
        let (sheet_idx, addr) = tax_rate_range.unwrap();
        assert_eq!(sheet_idx, 0);
        assert_eq!(addr.to_string(), "B1");
    }

    #[test]
    fn test_column_widths_and_row_heights_serialization() {
        let mut workbook = Workbook::new("Test");

        // Set custom column widths and row heights
        let sheet = workbook.active_sheet_mut();
        sheet.set_column_width("A".to_string(), 150.0);
        sheet.set_column_width("B".to_string(), 200.0);
        sheet.set_column_width("C".to_string(), 100.0);
        sheet.set_row_height(1, 30.0);
        sheet.set_row_height(2, 45.0);
        sheet.set_row_height(10, 60.0);

        // Add some cells to verify everything works together
        sheet
            .set(
                CellAddr::new("A", 1),
                Cell::new(100.0, Unit::simple("m", BaseDimension::Length)),
            )
            .unwrap();

        // Serialize
        let file = WorkbookFile::from_workbook(&workbook);
        let json = file.to_json().unwrap();

        // Verify JSON contains dimensions
        assert!(json.contains("column_widths"));
        assert!(json.contains("row_heights"));

        // Deserialize
        let file2 = WorkbookFile::from_json(&json).unwrap();
        let workbook2 = file2.to_workbook().unwrap();

        // Verify column widths are restored
        let sheet2 = workbook2.active_sheet();
        assert_eq!(sheet2.get_column_width("A"), Some(150.0));
        assert_eq!(sheet2.get_column_width("B"), Some(200.0));
        assert_eq!(sheet2.get_column_width("C"), Some(100.0));
        assert_eq!(sheet2.get_column_width("D"), None); // Not set

        // Verify row heights are restored
        assert_eq!(sheet2.get_row_height(1), Some(30.0));
        assert_eq!(sheet2.get_row_height(2), Some(45.0));
        assert_eq!(sheet2.get_row_height(10), Some(60.0));
        assert_eq!(sheet2.get_row_height(5), None); // Not set

        // Verify cell data still works
        let cell = sheet2.get(&CellAddr::new("A", 1)).unwrap();
        assert_eq!(cell.as_number(), Some(100.0));
        assert_eq!(cell.storage_unit().canonical(), "m");
    }
}
