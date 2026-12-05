//! Running the embedded Ruby 4 helper (rgssxp-ruby.exe), the same interpreter the runtime embeds.
use crate::error::{Code, Error, Result};
use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Output};

const VERSION_CHECK: &str = r#"abort "Ruby 4.0.7 x86 required" unless RUBY_VERSION=="4.0.7" && [0].pack("J").bytesize==4"#;

pub fn command(ruby: &Path) -> Command {
    let mut command = Command::new(ruby);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashes up behind the GUI.
        command.creation_flags(0x0800_0000);
    }
    command.arg("--disable-gems");
    command
}

pub fn run<I, S>(ruby: &Path, arguments: I) -> Result<Output>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    command(ruby).args(arguments).output().map_err(|error| Error::new(Code::Helper, format!("Cannot start {}: {error}", ruby.display())))
}

/// check_ruby: the helper must be the pinned Ruby 4.0.7 x86 build.
pub fn check(ruby: &Path) -> Result<()> {
    let output = run(ruby, ["-e", VERSION_CHECK])?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        return Err(Error::new(Code::Helper, if stderr.is_empty() { "Ruby syntax checker failed".to_string() } else { stderr }));
    }
    Ok(())
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}
