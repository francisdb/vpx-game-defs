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
    #[serde(default, rename = "ipdbUrl")]
    ipdb_url: Option<String>,
}

fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Fills in the IDs that are missing. Only real
/// machines get an IPDB number: the spreadsheet also has one for some originals,
/// of the machine they are based on.
pub fn link(machine: &mut Machine, entry: &Entry) {
    machine.vps_id.get_or_insert_with(|| entry.id.clone());
    if machine.kind == MachineKind::PhysicalPinball && machine.ipdb_id.is_none() {
        machine.ipdb_id = entry.ipdb_url.as_deref().and_then(ipdb_id);
    }
}

/// Authors put their own name where the maker of a real machine would be. Such a
/// table is an original in the spreadsheet, which does not know that maker.
pub fn correct_kind(machine: &mut Machine, entries: &[Entry]) {
    let Some(maker) = machine.manufacturer.as_deref().map(plain) else {
        return;
    };
    let makers = || {
        entries
            .iter()
            .filter_map(|e| Some((e, plain(e.manufacturer.as_deref()?))))
    };
    let name = plain(&machine.name);
    if !makers().any(|(_, m)| m.starts_with(&maker))
        && makers().any(|(e, m)| m == "original" && plain(&e.name) == name)
    {
        machine.manufacturer = None;
        machine.kind = MachineKind::OriginalTable;
    }
}

/// The number in `https://www.ipdb.org/machine.cgi?id=438`.
fn ipdb_id(url: &str) -> Option<u32> {
    let (site, query) = url.split_once('?')?;
    if !site.contains("ipdb.org/") {
        return None;
    }
    query
        .split('&')
        .find_map(|q| q.strip_prefix("id="))?
        .parse()
        .ok()
}

/// The entry with the ID of the machine, or else with the same name, maker and
/// year. `None` when there is no such entry, or more than one.
pub fn find<'a>(machine: &Machine, entries: &'a [Entry]) -> Option<&'a Entry> {
    if let Some(id) = &machine.vps_id {
        return entries.iter().find(|e| e.id == *id);
    }
    let maker = match (&machine.manufacturer, machine.kind) {
        (_, MachineKind::OriginalTable) => "original".to_string(),
        (Some(maker), _) => plain(maker),
        (None, _) => return None,
    };
    let name = plain(&machine.name);
    let mut found = entries.iter().filter(|e| {
        plain(&e.name) == name
            && match (e.year, machine.year) {
                // For an original, that is the year of one of its versions.
                (Some(a), Some(b)) if maker == "original" => a.abs_diff(b) <= 1,
                (a, b) => a.is_some() && a == b,
            }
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
            ipdb_url: Some("http://www.ipdb.org/machine.cgi?id=438".into()),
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
                ipdb_id: None,
            };
            find(&machine, &entries).map(|e| e.id.as_str())
        };
        assert_eq!(id("Total nuclear annihilation", "Spooky", 2017), Some("a"));
        assert_eq!(id("Jurassic Park", "Stern", 2020), None);
        assert_eq!(id("Twice", "Bally", 1980), None);
    }

    #[test]
    fn only_real_machines_get_an_ipdb_number() {
        let found = entry("a", "Capt. Fantastic", "Bally", 1976);
        let mut machine = Machine {
            name: "Capt. Fantastic".into(),
            manufacturer: None,
            year: Some(1976),
            kind: MachineKind::PhysicalPinball,
            vps_id: None,
            ipdb_id: None,
        };
        link(&mut machine, &found);
        assert_eq!(machine.vps_id.as_deref(), Some("a"));
        assert_eq!(machine.ipdb_id, Some(438));

        machine.kind = MachineKind::OriginalTable;
        machine.ipdb_id = None;
        link(&mut machine, &found);
        assert_eq!(machine.ipdb_id, None);
        assert_eq!(ipdb_id("https://example.com/?id=1"), None);
    }

    #[test]
    fn author_is_no_maker() {
        let entries = [
            entry("a", "MF DOOM", "Original", 2024),
            entry("b", "Fast Draw", "Gottlieb", 1975),
        ];
        let kind = |name: &str, maker: &str| {
            let mut machine = Machine {
                name: name.into(),
                manufacturer: Some(maker.into()),
                year: Some(2024),
                kind: MachineKind::PhysicalPinball,
                vps_id: None,
                ipdb_id: None,
            };
            correct_kind(&mut machine, &entries);
            machine.kind
        };
        assert_eq!(kind("MF Doom", "GOILL773"), MachineKind::OriginalTable);
        assert_eq!(kind("Fast Draw", "Gottlieb"), MachineKind::PhysicalPinball);
        assert_eq!(
            kind("Thunderbirds", "Homepin"),
            MachineKind::PhysicalPinball
        );
    }
}
