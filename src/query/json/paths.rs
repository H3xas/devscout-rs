use super::J;

pub(crate) fn path_json(key: &str) -> J {
    match crate::repo_path::RepoPath::from_key(key) {
        Ok(path) if path.utf8().is_none() => J::Obj(vec![
            ("encoding", J::Str("unix-bytes".to_string())),
            ("hex", J::Str(path.hex())),
        ]),
        _ => J::Str(key.to_string()),
    }
}

pub(crate) fn identifier_json(id: &str) -> J {
    if id.starts_with("\0unix:") {
        if let Some((file, symbol)) = id.split_once('#') {
            return J::Obj(vec![
                ("file", path_json(file)),
                ("symbol", J::Str(symbol.to_string())),
            ]);
        }
    }
    path_json(id)
}

pub(super) fn site_identifier_json(file: &str, suffix: &str) -> J {
    if file.starts_with("\0unix:") {
        J::Obj(vec![
            ("file", path_json(file)),
            ("symbol", J::Str(suffix.to_string())),
        ])
    } else {
        J::Str(format!("{file}:{suffix}"))
    }
}

#[cfg(test)]
mod tests {
    // The source identity uses a tagged Unix byte name.
    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_ac_8_import_text_is_not_a_source_identity() {
        let key = crate::repo_path::RepoPath::from_bytes(b"src/\xff.ts")
            .unwrap()
            .key();
        let row = crate::query::ImportRow {
            file: key.clone(),
            line: 1,
            target: key.clone(),
            source: String::new(),
            stale: false,
        };
        let value: serde_json::Value =
            serde_json::from_str(&super::super::j_import_row(&row).to_json_string()).unwrap();
        assert_eq!(value["file"]["encoding"], "unix-bytes");
        assert_eq!(value["target"], key);
    }
}
