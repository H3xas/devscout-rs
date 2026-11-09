use super::{Value, PATH_ENCODING};
use std::{io, path::Path};

pub(super) fn write_current_manifest(root: &Path, value: &Value) -> io::Result<()> {
    let mut value = value.clone();
    if let Value::Object(fields) = &mut value {
        fields.push(("path_encoding".into(), Value::string(PATH_ENCODING)));
    }
    crate::manifest::write_manifest(root, &value)
}
