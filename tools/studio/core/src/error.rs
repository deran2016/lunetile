use std::fmt;

/// What went wrong, in a form the GUI can turn into a plain sentence.
/// The message keeps the technical detail for "show details" and the CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    /// A file is damaged or not in the expected format.
    InvalidData,
    /// A file or folder could not be read or written.
    Io,
    /// The output already exists; nothing is overwritten.
    OutputExists,
    /// The chosen folder is not a project this tool supports.
    UnsupportedProject,
    /// The project has not been converted yet.
    NotConverted,
    /// Text is not valid in the declared or chosen encoding.
    Encoding,
    /// The RPG Maker editor is running and would overwrite the change.
    EditorRunning,
    /// Two sides changed since the last sync.
    SyncConflict,
    /// Scripts or data the converter has not reviewed.
    Unreviewed,
    /// Map, common or troop events contain Ruby code the converter has not reviewed.
    EventScripts,
    /// Ruby code inside events does not load on Ruby 4.
    EventSyntax,
    /// The tool itself failed unexpectedly.
    Internal,
    /// The bundled Ruby helper failed or is the wrong build.
    Helper,
    /// The runtime DLL or launcher does not match the verified build.
    Runtime,
    /// Project links (symlinks, junctions) need manual review.
    Links,
    /// Invalid arguments or option combinations.
    Usage,
}

#[derive(Debug, Clone)]
pub struct Error {
    pub code: Code,
    pub message: String,
}

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Error { code, message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Error::new(Code::Io, error.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::new(Code::InvalidData, message))
}
