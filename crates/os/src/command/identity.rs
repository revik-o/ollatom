use super::*;
use filesystem::FilesystemIdentity;
use std::fs::File;

pub(super) fn filesystem_identity(path: &Path, file: &File) -> Result<FilesystemIdentity, CommandError> {
    FilesystemIdentity::from_open_file(path, file).map_err(|error| CommandError::InvalidAuthorization(error.to_string()))
}
