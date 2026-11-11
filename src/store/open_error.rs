use std::fmt;
use std::path::PathBuf;

/// Admission refused before any `SQLite` operation.
#[derive(Debug)]
pub enum StoreAdmissionError {
    /// An owning index contains the store, sidecar, or a symlink component.
    Tracked {
        /// Selected database path.
        store: PathBuf,
        /// Offending path in an owning index.
        tracked: PathBuf,
    },
    /// Tracking could not be established reliably.
    CheckFailed {
        /// Selected database path.
        store: PathBuf,
    },
}

impl fmt::Display for StoreAdmissionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tracked { store, tracked } => write!(f,
                "store {store:?} was not opened: repository-tracked path {tracked:?}; remove the store paths from the Git index, then discard or regenerate untrusted copies before retrying"),
            Self::CheckFailed { store } => write!(f,
                "store tracking check failed for {store:?}: tracking could not be established; store was not opened; check Git availability and repository metadata before retrying"),
        }
    }
}

impl std::error::Error for StoreAdmissionError {}

/// A pre-open admission refusal or an ordinary `SQLite` failure.
#[derive(Debug)]
pub enum StoreOpenError {
    /// Admission refused before `SQLite`.
    Admission(StoreAdmissionError),
    /// An admitted store encountered a `SQLite` error.
    Sqlite(rusqlite::Error),
}

impl StoreOpenError {
    /// Whether admission refused before opening `SQLite`.
    pub fn is_admission_refusal(&self) -> bool {
        matches!(self, Self::Admission(_))
    }
}

impl fmt::Display for StoreOpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Admission(error) => error.fmt(f),
            Self::Sqlite(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for StoreOpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(match self {
            Self::Admission(error) => error,
            Self::Sqlite(error) => error,
        })
    }
}

impl From<rusqlite::Error> for StoreOpenError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<StoreAdmissionError> for StoreOpenError {
    fn from(error: StoreAdmissionError) -> Self {
        Self::Admission(error)
    }
}
