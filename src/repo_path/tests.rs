use super::*;

// Unix names can contain raw non-UTF-8 bytes and literal backslashes.
#[cfg(unix)]
#[test]
fn non_utf8_paths_ac_2_codec_separates_native_identities() {
    let names: &[&[u8]] = &[
        b"src/\xff.ts",
        b"src/\xfe.ts",
        "src/�.ts".as_bytes(),
        b"src/%ff.ts",
        b"src/\\xff.ts",
        b"src/plain.ts",
    ];
    let paths: Vec<_> = names
        .iter()
        .map(|p| RepoPath::from_bytes(p).unwrap())
        .collect();
    let keys: std::collections::HashSet<_> = paths.iter().map(RepoPath::key).collect();
    assert_eq!(keys.len(), names.len());
    for path in paths {
        assert_eq!(RepoPath::from_key(&path.key()).unwrap(), path);
        assert_eq!(path.extension(), "ts");
        assert!(path.in_scope("src"));
        assert!(!path.in_scope("sr"));
    }
}

#[test]
fn non_utf8_paths_ac_5_malformed_keys_are_refused() {
    for key in [
        "",
        "/a.ts",
        "a//b",
        "./a",
        "a/../b",
        "a/",
        "\0other:ff",
        "\0unix:f",
        "\0unix:FF",
        "\0unix:61",
        "\0unix:ff00",
        "\0unix:ff2f2e2e",
        "\0unix:2fff",
    ] {
        assert_eq!(
            RepoPath::from_key(key).unwrap_err().to_string(),
            INVALID_ENCODING,
            "{key:?}"
        );
    }
}

// The parent directory is represented by a raw Unix byte.
#[cfg(unix)]
#[test]
fn non_utf8_paths_ac_2_native_parent_and_join_keep_components() {
    let path = RepoPath::from_bytes(b"src/dir-\xff/entry.ts").unwrap();
    assert!(path.utf8().is_none());
    assert_eq!(path.file_name_utf8(), Some("entry.ts"));
    assert!(RepoPath::from_bytes(b"src/entry-\xff.ts")
        .unwrap()
        .file_name_utf8()
        .is_none());
    let parent = parent_key(&path.key()).unwrap();
    let joined = join_key(&parent, "../dir-\u{fffd}/other.ts").unwrap();
    assert_eq!(
        RepoPath::from_key(&joined).unwrap().bytes(),
        "src/dir-�/other.ts".as_bytes()
    );
    assert_eq!(
        RepoPath::from_key(&join_key(&parent, "./other.ts").unwrap())
            .unwrap()
            .bytes(),
        b"src/dir-\xff/other.ts"
    );
    assert!(join_key(&parent, "../../../escape.ts").is_none());
    assert_eq!(
        append_suffix(&strip_suffix(&path.key(), ".ts").unwrap(), ".js").unwrap(),
        RepoPath::from_bytes(b"src/dir-\xff/entry.js")
            .unwrap()
            .key()
    );
}

// The display label describes a raw Unix byte name.
#[cfg(unix)]
#[test]
fn non_utf8_paths_ac_8_human_paths_are_explicit_byte_literals() {
    let path = RepoPath::from_bytes(b"src/\xff\\name.cs").unwrap();
    assert_eq!(
        human_path(&path.key()),
        "unix-bytes b\"src/\\xff\\\\name.cs\""
    );
    assert_eq!(human_path("src/�.cs"), "src/�.cs");
}

// The ordering comparison includes non-UTF-8 Unix names.
#[cfg(unix)]
#[test]
fn non_utf8_paths_ac_2_stored_source_maps_use_native_order() {
    #[derive(serde::Serialize)]
    struct Table {
        #[serde(serialize_with = "super::serialize_source_map")]
        files: std::collections::BTreeMap<String, String>,
    }
    let paths = [
        b"src/plain.cs".as_slice(),
        "src/�.cs".as_bytes(),
        b"src/\xfe.cs",
        b"src/\xff.cs",
    ];
    let files = paths
        .iter()
        .map(|bytes| (RepoPath::from_bytes(bytes).unwrap().key(), "digest".into()))
        .collect();
    let text = serde_json::to_string(&Table { files }).unwrap();
    let value: crate::manifest::Value = serde_json::from_str(&text).unwrap();
    let actual: Vec<_> = value
        .get("files")
        .unwrap()
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, _)| RepoPath::from_key(key).unwrap().bytes().to_vec())
        .collect();
    assert_eq!(actual, paths);
}

#[test]
fn windows_relative_path_ac2_accepts_native_and_mixed_separators() {
    for input in [r"src\sub\café.ts", r"src\sub/café.ts", "src/sub/café.ts"] {
        let path = windows_relative_path(input).unwrap();
        assert_eq!(path.key(), "src/sub/café.ts");
        assert_eq!(RepoPath::from_key(&path.key()).unwrap(), path);
    }
}

#[test]
fn windows_relative_path_ac2_rejects_noncanonical_components_and_roots() {
    for input in [
        "",
        r"\file.ts",
        "/file.ts",
        r"C:\file.ts",
        "z:file.ts",
        r"\\server\share\file.ts",
        r"\\?\C:\file.ts",
        r"src\..\file.ts",
        r"src\.\file.ts",
        r"src\\file.ts",
        "src\\",
        "a\0b",
    ] {
        assert_eq!(
            windows_relative_path(input).unwrap_err().to_string(),
            INVALID_ENCODING,
            "{input:?}"
        );
    }
    assert!(validate_windows_bytes(br"src\file.ts").is_err());
    assert!(validate_windows_bytes(b"src/\xff.ts").is_err());
}
