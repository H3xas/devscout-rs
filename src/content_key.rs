// The content key of a mapped file, and what it says about the file now.
//
// `map` writes one key per file into the manifest. A query reads the manifest
// anyway, and it reads the bytes of each file it quotes, so it can tell
// whether a recorded line still describes the file without a further read.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::freshness::record::sha256_bytes;
use crate::manifest::Value;

/// The first 8 bytes of a file's SHA-256 digest, big-endian, as an i64: an
/// opaque reuse key. Freshness uses the full digest.
pub(crate) fn cache_key(digest: &[u8; 32]) -> i64 {
    i64::from_be_bytes(digest[0..8].try_into().expect("sha256 digest is 32 bytes"))
}

/// The key of every mapped file, as one manifest states them.
#[derive(Debug, Default)]
pub(crate) struct ContentKeys {
    keys: HashMap<String, i64>,
    // The validation of the call found no changed file in the whole index.
    all_current: AtomicBool,
}

impl ContentKeys {
    /// Reads the keys. A file that `map` could not read has the key 0 and is
    /// left out, like a file whose key is absent or malformed.
    pub(crate) fn from_manifest(manifest: &Value) -> ContentKeys {
        let entries = manifest.get("entries").and_then(Value::as_object);
        let keys = entries
            .unwrap_or_default()
            .iter()
            .filter_map(|(path, entry)| match entry.get("mtime") {
                Some(Value::Number(key)) => {
                    Some((path.clone(), key.as_i64().filter(|key| *key != 0)?))
                }
                _ => None,
            })
            .collect();
        ContentKeys {
            keys,
            ..ContentKeys::default()
        }
    }

    /// Records what the freshness validation of the call says about the whole
    /// index, so that a row without source text costs no file read.
    pub(crate) fn set_all_current(&self, current: bool) {
        self.all_current.store(current, Ordering::Relaxed);
    }

    /// Whether only the bytes of `file` can tell if it changed.
    pub(crate) fn needs_bytes(&self, file: &str) -> bool {
        !self.all_current.load(Ordering::Relaxed) && self.has(file)
    }

    /// Whether `map` recorded a key for `file`, so that it can be compared.
    pub(crate) fn has(&self, file: &str) -> bool {
        self.keys.contains_key(file)
    }

    /// Whether `file` differs from what `map` read. `bytes` is `None` for a
    /// file that cannot be read now. Without a recorded key nothing is known,
    /// and the answer is `false`.
    pub(crate) fn changed(&self, file: &str, bytes: Option<&[u8]>) -> bool {
        self.keys
            .get(file)
            .is_some_and(|key| bytes.map(|bytes| cache_key(&sha256_bytes(bytes))) != Some(*key))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_bytes_produce_the_same_key() {
        crate::test_process::run_test(None, || {
            assert_eq!(
                cache_key(&sha256_bytes(b"hello")),
                cache_key(&sha256_bytes(b"hello"))
            );
        })
    }

    #[test]
    fn different_bytes_produce_different_keys() {
        crate::test_process::run_test(None, || {
            assert_ne!(
                cache_key(&sha256_bytes(b"hello")),
                cache_key(&sha256_bytes(b"world"))
            );
        })
    }

    #[test]
    fn rows_after_edit_ac_5_only_a_recorded_key_can_report_a_change() {
        let entry = |key: Value| Value::object(vec![("mtime", key)]);
        let key = cache_key(&sha256_bytes(b"hello"));
        let manifest = Value::object(vec![(
            "entries",
            Value::object(vec![
                ("same.cs", entry(Value::number(key))),
                ("unread.cs", entry(Value::number(0))),
                ("text.cs", entry(Value::string("1"))),
            ]),
        )]);
        let keys = ContentKeys::from_manifest(&manifest);
        assert!(!keys.changed("same.cs", Some(b"hello")));
        assert!(keys.changed("same.cs", Some(b"world")));
        assert!(keys.changed("same.cs", None), "a deleted file changed");
        for file in ["unread.cs", "text.cs", "absent.cs"] {
            assert!(!keys.changed(file, Some(b"world")), "{file}");
            assert!(!keys.changed(file, None), "{file}");
        }
        assert!(!ContentKeys::default().changed("same.cs", None));
    }
}
