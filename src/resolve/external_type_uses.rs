use crate::graph::{ExternalTypeUse, FragRef};

use super::index::DefIndex;

pub(super) fn collect(file: &str, r: &FragRef, index: &DefIndex, rows: &mut Vec<ExternalTypeUse>) {
    if !crate::repo_path::has_suffix(file, ".cs")
        || !matches!(r.kind.as_str(), "uses-type" | "inherits")
        || r.type_parameter != Some(false)
        || r.type_arg_count != Some(0)
        || r.generic
        || index
            .simple_name_to_defs
            .get(&r.name)
            .is_some_and(|indices| {
                indices.iter().any(|&i| {
                    let d = &index.defs[i];
                    crate::parse::is_csharp(&d.file)
                        && r.qualified
                            .as_ref()
                            .is_none_or(|q| d.id.replace('+', ".") == *q)
                })
            })
    {
        return;
    }
    let row = ExternalTypeUse {
        name: r.name.clone(),
        qualified: r.qualified.clone(),
        file: file.into(),
        line: r.line,
    };
    if row.valid() {
        rows.push(row);
    }
}
