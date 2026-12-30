#[cfg(windows)]
use super::windows::restrict_windows_directory;
#[cfg(unix)]
use nix::{fcntl::OFlag, unistd::geteuid};
#[cfg(not(windows))]
use std::io::ErrorKind;
#[cfg(unix)]
use std::{
    fs::{OpenOptions, Permissions},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
};
use std::{io, path::Path};

pub fn restrict_directory_to_current_user(directory_path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        restrict_unix_directory(directory_path)
    }

    #[cfg(windows)]
    {
        restrict_windows_directory(directory_path)
    }

    #[cfg(not(any(unix, windows)))]
    {
        let _ = directory_path;

        Err(io::Error::new(
            ErrorKind::Unsupported,
            "owner-only directory permissions are unavailable on this platform",
        ))
    }
}

#[cfg(unix)]
fn restrict_unix_directory(directory_path: &Path) -> io::Result<()> {
    let mut directory_open_options = OpenOptions::new();

    directory_open_options
        .read(true)
        .custom_flags(OFlag::O_DIRECTORY.bits() | OFlag::O_NOFOLLOW.bits());

    let directory = directory_open_options.open(directory_path)?;
    let directory_metadata = directory.metadata()?;

    if !directory_metadata.is_dir() || directory_metadata.uid() != geteuid().as_raw() {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "private directory must be a current-user-owned directory",
        ));
    }

    directory.set_permissions(Permissions::from_mode(0o700))?;

    let secured_directory_metadata = directory.metadata()?;

    if secured_directory_metadata.mode() & 0o7777 != 0o700 {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "directory does not have owner-only permissions",
        ));
    }

    Ok(())
}
