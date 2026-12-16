use std::{fs, io, path::Path};

use super::{parse_record, record_path, RecordState};

/// The record file's bytes as one read found them. A `map` keeps them from
/// before its marker, so a run that fails before its first artifact write can
/// put the prior publication back exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RecordFile {
    /// No record file at all.
    Absent,
    /// The file's bytes, whatever they hold.
    Bytes(Vec<u8>),
    /// A file that is there but could not be read.
    Unreadable,
}

impl RecordFile {
    /// What these bytes certify, judged exactly as [`super::read_record`] judges the
    /// file: a file that cannot be read, or is not UTF-8, reads as missing.
    pub(crate) fn state(&self) -> RecordState {
        match self {
            RecordFile::Bytes(bytes) => match std::str::from_utf8(bytes) {
                Ok(text) => parse_record(text),
                Err(_) => RecordState::Missing,
            },
            RecordFile::Absent | RecordFile::Unreadable => RecordState::Missing,
        }
    }
}

/// Reads the record file once, as bytes.
pub(crate) fn read_record_file(root: &Path) -> RecordFile {
    let Ok(path) = record_path(root) else {
        return RecordFile::Unreadable;
    };
    match fs::read(path) {
        Ok(bytes) => RecordFile::Bytes(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => RecordFile::Absent,
        Err(_) => RecordFile::Unreadable,
    }
}

/// Puts a record file back as `prior` found it: its bytes by atomic rename, or,
/// when there was no file, no record file at all. The digest table is never
/// touched, because the marker never replaced it.
///
/// # Errors
///
/// The write or removal error, and an error for an unreadable prior file,
/// whose bytes are not known.
pub(crate) fn restore_record(root: &Path, prior: &RecordFile) -> io::Result<()> {
    let path = record_path(root)?;
    match prior {
        RecordFile::Bytes(bytes) => crate::atomic_file::replace(&path, bytes),
        RecordFile::Absent => match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        },
        RecordFile::Unreadable => Err(io::Error::other(
            "the prior record could not be read, so it cannot be restored",
        )),
    }
}
