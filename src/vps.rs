//! Finds games in the database of the Virtual Pinball Spreadsheet.
use crate::model::{Machine, MachineKind};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    manufacturer: Option<String>,
    #[serde(default)]
    year: Option<u16>,
}

fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The entry with the same name, maker and year. `None` when there is no such
/// entry, or more than one.
pub fn find<'a>(machine: &Machine, entries: &'a [Entry]) -> Option<&'a Entry> {
    let maker = match (&machine.manufacturer, machine.kind) {
        (_, MachineKind::OriginalTable) => "original".to_string(),
        (Some(maker), _) => plain(maker),
        (None, _) => return None,
    };
    let name = plain(&machine.name);
    let mut found = entries.iter().filter(|e| {
        plain(&e.name) == name
            && machine.year.is_some()
            && e.year == machine.year
            // "Spooky" is "Spooky Pinball" there.
            && plain(e.manufacturer.as_deref().unwrap_or("")).starts_with(&maker)
    });
    found.next().filter(|_| found.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str, manufacturer: &str, year: u16) -> Entry {
        Entry {
            id: id.into(),
            name: name.into(),
            manufacturer: Some(manufacturer.into()),
            year: Some(year),
        }
    }

    #[test]
    fn only_one_clear_match_counts() {
        let entries = [
            entry("a", "Total Nuclear Annihilation", "Spooky Pinball", 2017),
            entry("b", "Jurassic Park", "Stern", 2019),
            entry("c", "Twice", "Bally", 1980),
            entry("d", "Twice", "Bally", 1980),
        ];
        let id = |name: &str, maker: &str, year| {
            let machine = Machine {
                name: name.into(),
                manufacturer: Some(maker.into()),
                year: Some(year),
                kind: MachineKind::PhysicalPinball,
                vps_id: None,
            };
            find(&machine, &entries).map(|e| e.id.as_str())
        };
        assert_eq!(id("Total nuclear annihilation", "Spooky", 2017), Some("a"));
        assert_eq!(id("Jurassic Park", "Stern", 2020), None);
        assert_eq!(id("Twice", "Bally", 1980), None);
    }
}
