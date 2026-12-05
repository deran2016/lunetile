//! Opening folders, starting the game and finding the desktop.
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn open_folder(path: &Path) {
    let _ = Command::new("explorer.exe").arg(path).spawn();
}

/// Explorer window with the file selected.
pub fn show_file(path: &Path) {
    let _ = Command::new("explorer.exe").arg(format!("/select,{}", path.display())).spawn();
}

pub fn run_game(project: &Path) -> std::io::Result<()> {
    Command::new(project.join("Game.exe")).current_dir(project).spawn().map(|_| ())
}

/// The user's desktop, following OneDrive redirection.
#[cfg(windows)]
pub fn desktop() -> PathBuf {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    let mut raw: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: the out-pointer is valid and freed with CoTaskMemFree as documented.
    unsafe {
        if SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT as _, std::ptr::null_mut(), &mut raw) == 0 && !raw.is_null() {
            let length = (0..).take_while(|&index| *raw.add(index) != 0).count();
            let path = PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(raw, length)));
            CoTaskMemFree(raw as _);
            return path;
        }
        if !raw.is_null() {
            CoTaskMemFree(raw as _);
        }
    }
    std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Desktop")).unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(not(windows))]
pub fn desktop() -> PathBuf {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Desktop")).unwrap_or_else(|| PathBuf::from("."))
}
