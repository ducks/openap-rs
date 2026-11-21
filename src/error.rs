use std::path::PathBuf;

/// Errors while loading or interpreting a caller-supplied dataset.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid departure parameter: {0}")]
    InvalidDepartureParameter(&'static str),
    #[error("invalid aircraft type code: {0:?}")]
    InvalidTypeCode(String),
    #[error("invalid data directory: {0}")]
    InvalidDataDirectory(PathBuf),
    #[error("{kind} data for {code} was not found")]
    UnknownAircraft { kind: &'static str, code: String },
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid aircraft YAML in {path}: {source}")]
    AircraftYaml {
        path: PathBuf,
        #[source]
        source: serde_yaml::Error,
    },
    #[error("malformed {path} at line {line}: {message}")]
    Malformed {
        path: PathBuf,
        line: usize,
        message: String,
    },
    #[error("missing kinematic variable {0}")]
    MissingVariable(&'static str),
    #[error("dataset file {0} is too large")]
    FileTooLarge(PathBuf),
}

pub type Result<T> = std::result::Result<T, Error>;
