use crate::{FilesystemError, workspace::io_error};
use cap_fs_ext::MetadataExt;
use cap_std::fs::File as CapabilityFile;
#[cfg(feature = "serde")]
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::io::{Error, ErrorKind};
use std::{fs::File, path::Path};
#[cfg(windows)]
use win_file_id::{FileId, get_high_res_file_id};

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub enum FilesystemIdentity {
    Unix {
        device_identifier: u64,
        inode_identifier: u64,
    },

    Windows {
        volume_identifier: Vec<u8>,
        file_identifier: [u8; 16],
    },
}

impl FilesystemIdentity {
    pub(crate) fn from_metadata(path: &Path, metadata: &impl MetadataExt) -> Result<Self, FilesystemError> {
        #[cfg(unix)]
        {
            let _ = path;
            Ok(Self::Unix {
                device_identifier: metadata.dev(),
                inode_identifier: metadata.ino(),
            })
        }
        #[cfg(windows)]
        windows_identity(path, metadata)
    }

    pub fn from_open_file(path: &Path, file: &File) -> Result<Self, FilesystemError> {
        let file = CapabilityFile::from_std(file.try_clone().map_err(|source| io_error(path, source))?);
        let metadata = file.metadata().map_err(|source| io_error(path, source))?;
        Self::from_metadata(path, &metadata)
    }
}

#[cfg(windows)]
fn windows_identity(
    canonical_directory_path: &Path,
    opened_directory_metadata: &impl MetadataExt,
) -> Result<FilesystemIdentity, FilesystemError> {
    let file_identity =
        get_high_res_file_id(canonical_directory_path).map_err(|source| io_error(canonical_directory_path, source))?;

    let FileId::HighRes {
        volume_serial_number,
        file_id,
    } = file_identity
    else {
        return Err(io_error(
            canonical_directory_path,
            Error::new(
                ErrorKind::Unsupported,
                "high-resolution directory identity is unavailable",
            ),
        ));
    };

    let file_identifier_bytes = file_id.to_le_bytes();

    let opened_file_identifier = u64::from_le_bytes([
        file_identifier_bytes[0],
        file_identifier_bytes[1],
        file_identifier_bytes[2],
        file_identifier_bytes[3],
        file_identifier_bytes[4],
        file_identifier_bytes[5],
        file_identifier_bytes[6],
        file_identifier_bytes[7],
    ]);

    let opened_volume_identifier = volume_serial_number & u64::from(u32::MAX);
    let is_directory_changed = opened_directory_metadata.dev() != opened_volume_identifier
        || opened_directory_metadata.ino() != opened_file_identifier;

    if is_directory_changed {
        return Err(io_error(
            canonical_directory_path,
            Error::new(ErrorKind::InvalidData, "directory identity changed while it was opened"),
        ));
    }

    Ok(FilesystemIdentity::Windows {
        volume_identifier: volume_serial_number.to_le_bytes().to_vec(),
        file_identifier: file_id.to_le_bytes(),
    })
}
