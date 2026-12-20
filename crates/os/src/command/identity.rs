use super::*;

pub(super) fn filesystem_identity(
    path: &Path,
    file: &std::fs::File,
) -> Result<filesystem::FilesystemIdentity, CommandError> {
    filesystem::FilesystemIdentity::from_open_file(path, file)
        .map_err(|error| CommandError::InvalidAuthorization(error.to_string()))
}
