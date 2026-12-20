#[cfg(windows)]
use crate::permissions::{windows_file_access, windows_file_attribute};
use std::path::Path;

pub fn open_file_nofollow_read(path: &Path) -> std::io::Result<std::fs::File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;

        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(windows_file_access::FILE_SHARE_READ)
            .custom_flags(windows_file_attribute::OPEN_REPARSE_POINT)
            .open(path)
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags((nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK).bits())
            .open(path)
    }

    #[cfg(not(any(unix, windows)))]
    {
        std::fs::File::open(path)
    }
}

pub fn open_directory_nofollow(path: &Path) -> std::io::Result<std::fs::File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;

        std::fs::OpenOptions::new()
            .access_mode(0)
            .share_mode(windows_file_access::FILE_SHARE_READ | windows_file_access::FILE_SHARE_WRITE)
            .custom_flags(windows_file_attribute::BACKUP_SEMANTICS | windows_file_attribute::OPEN_REPARSE_POINT)
            .open(path)
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags((nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_DIRECTORY).bits())
            .open(path)
    }

    #[cfg(not(any(unix, windows)))]
    {
        std::fs::File::open(path)
    }
}
