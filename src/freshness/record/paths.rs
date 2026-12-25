use std::{fs, io, path::Path};

use super::{digest_path, record_path, DIGESTS_VERSION, RECORD_VERSION};

pub(crate) fn validate_path_encodings(root: &Path) -> io::Result<()> {
    for (path, version, fields) in [
        (digest_path(root)?, DIGESTS_VERSION, &["files"][..]),
        (
            record_path(root)?,
            RECORD_VERSION,
            &["dirty_at_map", "config_inputs"][..],
        ),
    ] {
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        validate_path_fields(&bytes, version, fields)?;
    }
    Ok(())
}

pub(crate) fn validate_record_paths(bytes: &[u8]) -> io::Result<()> {
    validate_path_fields(bytes, RECORD_VERSION, &["dirty_at_map", "config_inputs"])
}

fn validate_path_fields(bytes: &[u8], version: u32, fields: &[&str]) -> io::Result<()> {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return Ok(());
    };
    if value.get("version").and_then(serde_json::Value::as_u64) != Some(u64::from(version)) {
        return Ok(());
    }
    for field in fields {
        match value.get(*field) {
            Some(serde_json::Value::Object(entries)) => {
                for key in entries.keys() {
                    crate::repo_path::validate_key(key)?;
                    if *field == "config_inputs" && key.contains('\0') {
                        return Err(io::Error::other(crate::repo_path::INVALID_ENCODING));
                    }
                }
            }
            Some(serde_json::Value::Array(entries)) => {
                for entry in entries {
                    let key = entry
                        .as_str()
                        .ok_or_else(|| io::Error::other(crate::repo_path::INVALID_ENCODING))?;
                    crate::repo_path::validate_key(key)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}
