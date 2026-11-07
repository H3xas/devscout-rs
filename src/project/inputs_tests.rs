use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

fn root() -> std::path::PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "project-inputs-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn transport_usings_ac_5_shared_bytes_and_recertification() {
    let root = root();
    fs::write(root.join("Shared.props"), b"first").unwrap();
    let mut inputs = ProjectInputSnapshot::new(&root).unwrap();
    let first = inputs.read("Shared.props");
    fs::write(root.join("Shared.props"), b"later").unwrap();
    assert_eq!(inputs.read("Shared.props"), first);
    let mut digests = BTreeMap::new();
    inputs.record(&mut digests);
    assert_eq!(digests["Shared.props"], sha256_hex(b"first"));
    assert!(inputs.certify().is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn transport_usings_ac_5_missing_input_appearance_is_not_certifiable() {
    let root = root();
    let mut inputs = ProjectInputSnapshot::new(&root).unwrap();
    assert_eq!(inputs.read("Flag.txt"), Observation::Missing);
    assert!(inputs.certify().is_ok());
    fs::write(root.join("Flag.txt"), b"present").unwrap();
    assert!(inputs.certify().is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn transport_usings_ac_4_symlinks_and_escaping_paths_are_excluded() {
    let root = root();
    let mut inputs = ProjectInputSnapshot::new(&root).unwrap();
    assert_eq!(inputs.read("../outside"), Observation::Excluded);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("absent", root.join("link")).unwrap();
        assert_eq!(inputs.read("link"), Observation::Excluded);
        assert!(inputs.certify().is_err());
    }
    fs::remove_dir_all(root).unwrap();
}
