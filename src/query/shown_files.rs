// The files that a resolved answer names in the format that was asked for. A
// later line of a batch compares them with the index, so the list holds every
// place that the format prints, also those that carry no mark of their own, and
// no place that it leaves out.

use super::bus::BusHopRow;
use super::coverage::TestsModel;
use super::impact::ImpactModel;
use super::refs::RefsModel;
use super::refs_tables::{InboundRow, OutboundRow, Table};

/// The output format of an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Text,
    Compact,
    Json,
}

impl Format {
    /// The format that the output flags select.
    pub(crate) fn of(json: bool, compact: bool) -> Format {
        match (json, compact) {
            (true, _) => Format::Json,
            (false, true) => Format::Compact,
            (false, false) => Format::Text,
        }
    }

    // A compact row is a place alone, without the place that it leads to.
    fn has_targets(self) -> bool {
        self != Format::Compact
    }
}

fn inbound<'a>(files: &mut Vec<&'a str>, table: &'a Table<InboundRow>) {
    files.extend(table.rows.iter().map(|row| row.file.as_str()));
}

fn outbound<'a>(files: &mut Vec<&'a str>, table: &'a Table<OutboundRow>, format: Format) {
    for row in &table.rows {
        files.push(&row.file);
        files.extend(format.has_targets().then_some(row.to_file.as_str()));
    }
}

fn bus<'a>(files: &mut Vec<&'a str>, table: &'a Table<BusHopRow>, format: Format) {
    for row in &table.rows {
        files.push(&row.file);
        files.extend(format.has_targets().then_some(row.to_file.as_str()));
    }
}

// The file inside an identifier such as `src/a.ts#open`.
fn file_of_id(id: &str) -> Option<&str> {
    id.rsplit_once('#').map(|(file, _)| file)
}

impl RefsModel {
    pub(crate) fn shown_files(&self, format: Format) -> Vec<&str> {
        let mut files: Vec<&str> = self.sites.iter().map(|site| site.file.as_str()).collect();
        let tables = &self.inbound;
        for table in [
            &tables.inherits,
            &tables.uses_type,
            &tables.uses_member,
            &tables.implements,
            &tables.overrides,
        ] {
            inbound(&mut files, table);
        }
        for (_, table) in tables.ts.named() {
            inbound(&mut files, table);
        }
        if let Some(tables) = &self.outbound {
            for table in [
                &tables.inherits,
                &tables.uses_type,
                &tables.uses_member,
                &tables.implements,
                &tables.overrides,
            ] {
                outbound(&mut files, table, format);
            }
            for (_, table) in tables.ts.named() {
                outbound(&mut files, table, format);
            }
            files.extend(tables.imports.rows.iter().map(|row| row.file.as_str()));
        }
        for table in [&self.ambiguous.inbound, &self.ambiguous.outbound] {
            files.extend(table.rows.iter().map(|row| row.file.as_str()));
        }
        bus(&mut files, &self.bus, format);
        for group in &self.interface_callers {
            files.extend(group.sites.iter().map(|site| site.file.as_str()));
            inbound(&mut files, &group.callers);
        }
        files
    }
}

impl TestsModel {
    pub(crate) fn shown_files(&self, format: Format) -> Vec<&str> {
        let mut files: Vec<&str> = file_of_id(&self.symbol).into_iter().collect();
        if format == Format::Json {
            files.extend(self.def_files.iter().map(String::as_str));
        }
        files.extend(self.rows.iter().map(|row| row.file.as_str()));
        bus(&mut files, &self.bus, format);
        for hint in &self.name_hint {
            files.push(&hint.file);
            files.extend(hint.references.iter().filter_map(|id| file_of_id(id)));
        }
        files
    }
}

impl ImpactModel {
    pub(crate) fn shown_files(&self, format: Format) -> Vec<&str> {
        let mut files: Vec<&str> = self.seed_files.iter().map(String::as_str).collect();
        for row in &self.rows {
            files.push(&row.file);
            let route = row.bus_origin.as_ref().filter(|_| row.bus_only);
            if let Some(origin) = route.filter(|_| format.has_targets()) {
                files.extend((format == Format::Json).then_some(origin.file.as_str()));
                files.push(&origin.to_file);
            }
        }
        files.extend(self.braked_files.iter().map(|braked| braked.file.as_str()));
        files
    }
}
