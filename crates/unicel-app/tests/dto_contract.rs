//! The command DTOs and the frontend's TypeScript types cannot drift apart.
//!
//! The frontend's types for what the commands return are written by hand in
//! `src/api/dtos.ts`. Both sides are checked against one fixture,
//! `src/api/dto-contract.json`:
//! - this test serialises one fully populated instance of every DTO the
//!   commands return, and every variant of the enums they carry, and
//!   compares the JSON field names (and enum strings) with the fixture;
//! - `src/api/dtos.test.ts` compares typed TypeScript samples with it.
//!
//! A field added, removed or renamed in Rust fails here; one changed only in
//! TypeScript fails there (or in `tsc`). To accept an intended Rust change,
//! run this test with `UPDATE_DTO_CONTRACT=1` to rewrite the fixture, then
//! update `src/api/dtos.ts` until the Vitest test passes.

use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use unicel_app::{BugReportPayload, ExportedFile};
use unicel_app::{CellData, CellValueData, NamedRangeInfo, WorkbookInfo};
use unicel_app::{CommandError, ErrorKind, HistoryState};
use unicel_core::display::{UnitGroup, UnitOption, UnitSystem};
use unicel_core::formats::json::LoadWarning;
use unicel_core::settings::{MetricSystem, UnitPreferences};
use unicel_core::workbook::DisplayPreference;

/// Field names (structs) or strings (enums), sorted.
type Contract = BTreeMap<String, BTreeMap<String, Vec<String>>>;

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../src/api/dto-contract.json")
}

/// The sorted keys of a serialised struct. Every field must be populated
/// (not `null`), so the instance shows every field it can have.
fn fields<T: Serialize>(name: &str, value: &T) -> Vec<String> {
    let json = serde_json::to_value(value).unwrap();
    let Value::Object(map) = json else {
        panic!("{name} does not serialise to a JSON object: {json}");
    };
    for (key, field) in &map {
        assert!(
            !field.is_null(),
            "the sample {name} in this test leaves `{key}` empty; populate it"
        );
    }
    map.keys().cloned().collect()
}

/// The JSON string an enum value serialises to.
fn string_of<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value).unwrap() {
        Value::String(s) => s,
        other => panic!("expected a JSON string, got {other}"),
    }
}

fn sorted(mut items: Vec<String>) -> Vec<String> {
    items.sort();
    items
}

/// Every error kind. The match makes a new kind fail to compile here until
/// it is listed.
fn error_kinds() -> Vec<ErrorKind> {
    for kind in ErrorKind::ALL {
        match kind {
            ErrorKind::NoWorkbook
            | ErrorKind::InvalidAddress
            | ErrorKind::InvalidInput
            | ErrorKind::CircularReference
            | ErrorKind::NameExists
            | ErrorKind::NameNotFound
            | ErrorKind::SheetExists
            | ErrorKind::SheetNotFound
            | ErrorKind::Io
            | ErrorKind::FileFormat
            | ErrorKind::Export
            | ErrorKind::Internal => {}
        }
    }
    ErrorKind::ALL.to_vec()
}

fn display_preferences() -> Vec<DisplayPreference> {
    let all = [
        DisplayPreference::AsEntered,
        DisplayPreference::Metric,
        DisplayPreference::Imperial,
    ];
    for preference in all {
        match preference {
            DisplayPreference::AsEntered
            | DisplayPreference::Metric
            | DisplayPreference::Imperial => {}
        }
    }
    all.to_vec()
}

fn metric_systems() -> Vec<MetricSystem> {
    let all = [MetricSystem::CGS, MetricSystem::MKS];
    for system in &all {
        match system {
            MetricSystem::CGS | MetricSystem::MKS => {}
        }
    }
    all.to_vec()
}

fn unit_systems() -> Vec<UnitSystem> {
    let all = [UnitSystem::Metric, UnitSystem::Imperial];
    for system in all {
        match system {
            UnitSystem::Metric | UnitSystem::Imperial => {}
        }
    }
    all.to_vec()
}

/// One of each `CellValueData` variant, named by its tag.
fn cell_values() -> Vec<(&'static str, CellValueData)> {
    let all = vec![
        ("Empty", CellValueData::Empty),
        ("Number", CellValueData::Number { value: 1.5 }),
        ("Text", CellValueData::Text { text: "t".into() }),
        (
            "Error",
            CellValueData::Error {
                message: "e".into(),
            },
        ),
        ("Boolean", CellValueData::Boolean { value: true }),
    ];
    for (_, value) in &all {
        match value {
            CellValueData::Empty
            | CellValueData::Number { .. }
            | CellValueData::Text { .. }
            | CellValueData::Error { .. }
            | CellValueData::Boolean { .. } => {}
        }
    }
    all
}

/// What the Rust side serialises to, in the fixture's shape.
fn rust_contract() -> Contract {
    let mut structs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut add = |name: &str, keys: Vec<String>| {
        structs.insert(name.to_string(), keys);
    };

    add(
        "WorkbookInfo",
        fields(
            "WorkbookInfo",
            &WorkbookInfo {
                name: "Book".into(),
                sheet_names: vec!["Sheet1".into()],
                active_sheet_index: 0,
                is_dirty: true,
            },
        ),
    );
    add(
        "CellData",
        fields(
            "CellData",
            &CellData {
                value: CellValueData::Number { value: 1.0 },
                storage_unit: "m".into(),
                display_unit: Some("ft".into()),
                formula: Some("=A1".into()),
                warning: Some("w".into()),
                display_text: "3.28 ft".into(),
                edit_text: "=A1".into(),
            },
        ),
    );
    for (tag, value) in cell_values() {
        add(
            &format!("CellValueData.{tag}"),
            fields("CellValueData", &value),
        );
    }
    let mut rates = HashMap::new();
    rates.insert("EUR".to_string(), 0.9);
    add(
        "UnitPreferences",
        fields(
            "UnitPreferences",
            &UnitPreferences {
                currency_rates: rates,
                ..UnitPreferences::default()
            },
        ),
    );
    let option = UnitOption {
        symbol: "m".into(),
        label: "Meter (m)".into(),
        system: Some(UnitSystem::Metric),
    };
    add("UnitOption", fields("UnitOption", &option));
    add(
        "UnitGroup",
        fields(
            "UnitGroup",
            &UnitGroup {
                dimension: "Length".into(),
                units: vec![option],
            },
        ),
    );
    add(
        "NamedRangeInfo",
        fields(
            "NamedRangeInfo",
            &NamedRangeInfo {
                name: "price".into(),
                sheet_index: 0,
                cell_address: "A1".into(),
            },
        ),
    );
    add(
        "HistoryState",
        fields(
            "HistoryState",
            &HistoryState {
                can_undo: true,
                can_redo: true,
                undo_label: Some("Edit A1".into()),
                redo_label: Some("Edit B1".into()),
            },
        ),
    );
    add(
        "LoadWarning",
        fields(
            "LoadWarning",
            &LoadWarning {
                sheet: Some("Sheet1".into()),
                cell: Some("A1".into()),
                message: "m".into(),
            },
        ),
    );
    add(
        "CommandError",
        fields(
            "CommandError",
            &CommandError::new(ErrorKind::Io, "File not found"),
        ),
    );
    add(
        "BugReportPayload",
        fields(
            "BugReportPayload",
            &BugReportPayload {
                recipient: "r".into(),
                subject: "s".into(),
                body: "b".into(),
            },
        ),
    );
    add(
        "ExportedFile",
        fields(
            "ExportedFile",
            &ExportedFile {
                path: "/Documents/Unicel/Exports/Budget.xlsx".into(),
                file_name: "Budget.xlsx".into(),
            },
        ),
    );

    let mut enums: BTreeMap<String, Vec<String>> = BTreeMap::new();
    enums.insert(
        "ErrorKind".into(),
        sorted(error_kinds().iter().map(string_of).collect()),
    );
    enums.insert(
        "DisplayPreference".into(),
        sorted(
            display_preferences()
                .into_iter()
                .map(|p| p.name().to_string())
                .collect(),
        ),
    );
    enums.insert(
        "MetricSystem".into(),
        sorted(metric_systems().iter().map(string_of).collect()),
    );
    enums.insert(
        "UnitSystem".into(),
        sorted(unit_systems().iter().map(string_of).collect()),
    );
    enums.insert(
        "CellValueData".into(),
        sorted(
            cell_values()
                .iter()
                .map(|(_, value)| {
                    let json = serde_json::to_value(value).unwrap();
                    json["type"].as_str().unwrap().to_string()
                })
                .collect(),
        ),
    );

    let mut contract = Contract::new();
    contract.insert("structs".into(), structs);
    contract.insert("enums".into(), enums);
    contract
}

/// Each difference between Rust and the fixture, as a line.
fn differences(rust: &Contract, fixture: &Contract) -> Vec<String> {
    let mut lines = Vec::new();
    let empty = BTreeMap::new();
    for section in ["structs", "enums"] {
        let ours = rust.get(section).unwrap_or(&empty);
        let theirs = fixture.get(section).unwrap_or(&empty);
        let names: std::collections::BTreeSet<&String> = ours.keys().chain(theirs.keys()).collect();
        for name in names {
            match (ours.get(name), theirs.get(name)) {
                (Some(a), Some(b)) if a == b => {}
                (Some(a), Some(b)) => {
                    let only_rust: Vec<&String> = a.iter().filter(|k| !b.contains(k)).collect();
                    let only_fixture: Vec<&String> = b.iter().filter(|k| !a.contains(k)).collect();
                    lines.push(format!(
                        "{section}.{name}: only in Rust {only_rust:?}, only in the fixture {only_fixture:?}"
                    ));
                }
                (Some(_), None) => {
                    lines.push(format!("{section}.{name}: missing from the fixture"))
                }
                (None, Some(_)) => lines.push(format!(
                    "{section}.{name}: in the fixture but no longer checked here"
                )),
                (None, None) => unreachable!(),
            }
        }
    }
    lines
}

#[test]
fn command_dtos_match_the_frontend_contract() {
    let rust = rust_contract();
    let path = fixture_path();

    if std::env::var("UPDATE_DTO_CONTRACT").as_deref() == Ok("1") {
        let text = serde_json::to_string_pretty(&rust).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
        eprintln!("Rewrote {}", path.display());
        return;
    }

    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let fixture: Contract = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{} is not a valid contract: {e}", path.display()));

    let lines = differences(&rust, &fixture);
    assert!(
        lines.is_empty(),
        "The Rust command DTOs no longer match src/api/dto-contract.json:\n  {}\n\n\
         If the Rust change is intended: rerun this test with UPDATE_DTO_CONTRACT=1 to \
         rewrite the fixture, then update the TypeScript types in src/api/dtos.ts (and the \
         samples in src/api/dtos.test.ts) until `npx vitest run src/api/dtos.test.ts` passes.\n\
         If it is not intended: change the Rust DTO back.",
        lines.join("\n  ")
    );
}

#[test]
fn the_contract_compares_names_not_just_counts() {
    // A renamed field must show up on both sides of the difference.
    let mut rust = rust_contract();
    let fixture = rust.clone();
    let info = rust
        .get_mut("structs")
        .unwrap()
        .get_mut("WorkbookInfo")
        .unwrap();
    info.retain(|k| k != "name");
    info.push("renamed_field".into());
    info.sort();
    let lines = differences(&rust, &fixture);
    assert_eq!(
        lines,
        vec![
            r#"structs.WorkbookInfo: only in Rust ["renamed_field"], only in the fixture ["name"]"#
        ]
    );
}
