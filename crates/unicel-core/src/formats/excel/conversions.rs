//! The conversion factors an export needs, and the Excel names they get.
//!
//! Each entry becomes one row of the `Conversions` sheet and one or two
//! defined names: `<name>_m` (the multiplier, column B) and, when the
//! conversion has an offset (temperature), `<name>_o` (column C). Formulas
//! refer to the factors through these names because Unicel's formula
//! grammar has no sheet-qualified references, and the exporter checks every
//! formula by evaluating it with that grammar.

use std::collections::HashSet;

/// One conversion factor written to the `Conversions` sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct ConversionEntry {
    /// Base of the defined names (`<name>_m`, `<name>_o`).
    pub name: String,
    /// Multiplier: `converted = value * multiplier + offset`.
    pub multiplier: f64,
    /// Offset (non-zero only for temperature).
    pub offset: f64,
    /// Unit converted from.
    pub from_unit: String,
    /// Unit converted to.
    pub to_unit: String,
    /// What the factor is for.
    pub description: String,
}

impl ConversionEntry {
    /// The defined name holding the multiplier.
    pub fn multiplier_name(&self) -> String {
        format!("{}_m", self.name)
    }

    /// The defined name holding the offset.
    pub fn offset_name(&self) -> String {
        format!("{}_o", self.name)
    }

    /// Whether the conversion has an offset (and so an `_o` name).
    pub fn has_offset(&self) -> bool {
        self.offset != 0.0
    }
}

/// What kind of factor an entry is, for de-duplication.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum FactorKind {
    /// Express a value of `from` in `to`.
    Convert,
    /// The scale factor `from <op> to` applies when units cancel.
    Scale(&'static str),
}

/// The conversion entries of one export, with unique, Excel-safe names.
#[derive(Debug, Default, Clone)]
pub struct ConversionTable {
    entries: Vec<ConversionEntry>,
    keys: Vec<(FactorKind, String, String)>,
    /// Lower-case names already in use (Excel names ignore case).
    taken: HashSet<String>,
}

impl ConversionTable {
    /// A table whose names avoid `reserved` (the workbook's own names).
    pub fn new(reserved: impl IntoIterator<Item = String>) -> Self {
        Self {
            entries: Vec::new(),
            keys: Vec::new(),
            taken: reserved.into_iter().map(|n| n.to_lowercase()).collect(),
        }
    }

    /// The entries, in the order they were added.
    pub fn entries(&self) -> &[ConversionEntry] {
        &self.entries
    }

    /// Consume the table, keeping the entries.
    pub fn into_entries(self) -> Vec<ConversionEntry> {
        self.entries
    }

    /// Add (or find) a factor and return its entry.
    pub(crate) fn register(
        &mut self,
        kind: FactorKind,
        from: &str,
        to: &str,
        multiplier: f64,
        offset: f64,
    ) -> ConversionEntry {
        let key = (kind.clone(), from.to_string(), to.to_string());
        if let Some(index) = self.keys.iter().position(|k| *k == key) {
            return self.entries[index].clone();
        }

        let (base, description) = match kind {
            FactorKind::Convert => (
                format!("{}_to_{}", sanitize(from), sanitize(to)),
                if offset != 0.0 {
                    format!("Convert {from} to {to}: value * {multiplier} + {offset}")
                } else {
                    format!("Convert {from} to {to}: value * {multiplier}")
                },
            ),
            FactorKind::Scale(op) => (
                format!(
                    "scale_{}_{}_{}",
                    sanitize(from),
                    if op == "*" { "times" } else { "per" },
                    sanitize(to)
                ),
                format!(
                    "Scale factor Unicel applies when units cancel in ({from}) {op} ({to}): {multiplier}"
                ),
            ),
        };
        let name = self.unique(base);
        let entry = ConversionEntry {
            name,
            multiplier,
            offset,
            from_unit: from.to_string(),
            to_unit: to.to_string(),
            description,
        };
        self.keys.push(key);
        self.entries.push(entry.clone());
        entry
    }

    /// The value of a defined name this table created (`<name>_m` or
    /// `<name>_o`), if it is one.
    pub fn value_of(&self, defined_name: &str) -> Option<f64> {
        self.entries.iter().find_map(|e| {
            if defined_name == e.multiplier_name() {
                Some(e.multiplier)
            } else if e.has_offset() && defined_name == e.offset_name() {
                Some(e.offset)
            } else {
                None
            }
        })
    }

    fn unique(&mut self, base: String) -> String {
        let base = if base.starts_with(|c: char| c.is_ascii_lowercase()) {
            base
        } else {
            format!("u_{base}")
        };
        // Excel limits names to 255 characters; leave room for suffixes.
        let base: String = base.chars().take(200).collect();
        let mut candidate = base.clone();
        let mut n = 2;
        while [
            &candidate,
            &format!("{candidate}_m"),
            &format!("{candidate}_o"),
        ]
        .iter()
        .any(|name| self.taken.contains(&name.to_lowercase()))
        {
            candidate = format!("{base}_{n}");
            n += 1;
        }
        for name in [
            candidate.clone(),
            format!("{candidate}_m"),
            format!("{candidate}_o"),
        ] {
            self.taken.insert(name.to_lowercase());
        }
        candidate
    }
}

/// A unit symbol as a fragment of a defined name: lower-case letters,
/// digits and underscores only.
fn sanitize(unit: &str) -> String {
    let mut out = String::new();
    for ch in unit.chars() {
        match ch {
            c if c.is_ascii_alphanumeric() => out.push(c.to_ascii_lowercase()),
            '$' => out.push_str("dollar"),
            '%' => out.push_str("pct"),
            '/' => out.push_str("_per_"),
            '*' => out.push('_'),
            '^' => {}
            '-' => out.push_str("neg"),
            _ => out.push('_'),
        }
    }
    if out.is_empty() {
        out.push_str("unit");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_lower_case_unique_and_avoid_reserved_names() {
        let mut table = ConversionTable::new(["cm_to_m".to_string()]);
        let a = table.register(FactorKind::Convert, "cm", "m", 0.01, 0.0);
        assert_eq!(a.name, "cm_to_m_2");
        let b = table.register(FactorKind::Convert, "cm", "m", 0.01, 0.0);
        assert_eq!(a, b, "the same conversion is registered once");
        let c = table.register(FactorKind::Convert, "$/GB", "$/MB", 1.0 / 1024.0, 0.0);
        assert_eq!(c.name, "dollar_per_gb_to_dollar_per_mb");
        let d = table.register(FactorKind::Convert, "Mb", "MB", 0.125, 0.0);
        let e = table.register(FactorKind::Convert, "MB", "mb", 8.0, 0.0);
        assert_ne!(d.name.to_lowercase(), e.name.to_lowercase());
        assert_eq!(table.entries().len(), 4);
    }

    #[test]
    fn offset_names_resolve_only_when_there_is_an_offset() {
        let mut table = ConversionTable::default();
        let t = table.register(FactorKind::Convert, "C", "F", 1.8, 32.0);
        assert_eq!(t.name, "c_to_f");
        assert_eq!(table.value_of("c_to_f_m"), Some(1.8));
        assert_eq!(table.value_of("c_to_f_o"), Some(32.0));
        let s = table.register(FactorKind::Scale("*"), "MB", "$/KB", 1024.0, 0.0);
        assert_eq!(s.name, "scale_mb_times_dollar_per_kb");
        assert_eq!(table.value_of("scale_mb_times_dollar_per_kb_o"), None);
    }
}
