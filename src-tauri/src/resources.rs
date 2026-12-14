//! `get_example_workbook_path`: where an example workbook is on this
//! machine. The examples are bundled from `src-tauri/examples`
//! (`tauri.conf.json` resources).

use crate::platform::{Current, Platform};
use tauri::Manager;
use unicel_app::{CommandError, ErrorKind};

/// The path of the example workbook `filename`: the platform's own copy
/// (iOS seeds them into the app's folder), else the bundled resource, else
/// (in a development build only) the file in `src-tauri/examples`.
pub(crate) fn example_workbook_path(
    app: tauri::AppHandle,
    filename: String,
) -> Result<String, CommandError> {
    // Only a bare file name inside the examples folder may be asked for.
    unicel_app::validate_example_filename(&filename)?;

    // On iOS: the copy seeded into the app's folder, else the bundled file.
    if let Some(path) = Current::example_workbook_path(&app, &filename)? {
        return Ok(path.to_string_lossy().to_string());
    }

    // Try to resolve as a bundled resource first (works in production)
    let resource_path = format!("examples/{}", filename);
    if let Ok(path) = app
        .path()
        .resolve(&resource_path, tauri::path::BaseDirectory::Resource)
    {
        if path.exists() {
            return Ok(path.to_string_lossy().to_string());
        }
    }

    // Fallback for development builds only: look in src-tauri/examples/.
    // Release builds must not carry the build machine's source path.
    #[cfg(debug_assertions)]
    {
        let dev_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("examples")
            .join(&filename);

        if dev_path.exists() {
            return Ok(dev_path.to_string_lossy().to_string());
        }
    }

    Err(CommandError::new(
        ErrorKind::Io,
        format!("Example file not found: {}", filename),
    ))
}

#[cfg(test)]
mod tests {
    use unicel_app::{example_workbooks, validate_example_filename};

    /// The listed examples are the bundled resources (`examples/*.usheet`
    /// relative to `src-tauri`, as `tauri.conf.json` and the debug fallback
    /// in `get_example_workbook_path` resolve them).
    #[test]
    fn every_listed_example_exists_and_has_a_valid_name() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let examples = example_workbooks();
        assert!(!examples.is_empty());
        for (file, title) in examples {
            validate_example_filename(&file).unwrap();
            assert!(!title.is_empty());
            assert!(dir.join(&file).is_file(), "{file} is not in {dir:?}");
        }
    }
}
