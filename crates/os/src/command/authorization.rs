use super::*;

pub(super) fn validate_authorization_identity(
    authorization: &SandboxedCommandAuthorization,
) -> Result<(), CommandError> {
    if authorization.filesystem_policy.workspace_directory.parent().is_none()
        || authorization
            .filesystem_policy
            .additional_read_only_directories
            .iter()
            .chain(&authorization.filesystem_policy.executable_search_directories)
            .chain(&authorization.filesystem_policy.read_only_system_directories)
            .any(|directory| directory.parent().is_none())
    {
        return Err(CommandError::InvalidAuthorization(
            "filesystem root cannot be granted to the sandbox".into(),
        ));
    }

    let _pinned_workspace = open_authorized_workspace(authorization)?;
    let _pinned_executable = open_authorized_executable(authorization)?;

    Ok(())
}

pub(super) fn open_authorized_executable(
    authorization: &SandboxedCommandAuthorization,
) -> Result<std::fs::File, CommandError> {
    let pinned_executable = open_executable_without_replacement(&authorization.executable_path)?;

    validate_pinned_executable_path(authorization, &pinned_executable)?;

    Ok(pinned_executable)
}

pub(super) fn open_authorized_workspace(
    authorization: &SandboxedCommandAuthorization,
) -> Result<std::fs::File, CommandError> {
    let pinned_workspace = open_directory_without_replacement(&authorization.filesystem_policy.workspace_directory)?;

    validate_pinned_workspace_path(authorization, &pinned_workspace)?;

    Ok(pinned_workspace)
}

pub(super) fn validate_pinned_executable_path(
    authorization: &SandboxedCommandAuthorization,
    pinned_executable: &std::fs::File,
) -> Result<(), CommandError> {
    let pinned_metadata = pinned_executable
        .metadata()
        .map_err(|error| CommandError::InvalidAuthorization(error.to_string()))?;

    let executable_path_metadata = std::fs::symlink_metadata(&authorization.executable_path)
        .map_err(|error| CommandError::InvalidAuthorization(error.to_string()))?;

    if executable_path_metadata.file_type().is_symlink()
        || !executable_path_metadata.is_file()
        || !pinned_metadata.is_file()
        || filesystem_identity(&authorization.executable_path, pinned_executable)? != authorization.executable_identity
        || filesystem_identity(
            &authorization.executable_path,
            &open_executable_without_replacement(&authorization.executable_path)?,
        )? != authorization.executable_identity
    {
        return Err(CommandError::InvalidAuthorization(
            "approved executable identity changed".into(),
        ));
    }

    Ok(())
}

pub(super) fn validate_pinned_workspace_path(
    authorization: &SandboxedCommandAuthorization,
    pinned_workspace: &std::fs::File,
) -> Result<(), CommandError> {
    let pinned_metadata = pinned_workspace
        .metadata()
        .map_err(|error| CommandError::InvalidAuthorization(error.to_string()))?;

    let workspace_path_metadata = std::fs::symlink_metadata(&authorization.filesystem_policy.workspace_directory)
        .map_err(|error| CommandError::InvalidAuthorization(error.to_string()))?;

    if workspace_path_metadata.file_type().is_symlink()
        || !workspace_path_metadata.is_dir()
        || !pinned_metadata.is_dir()
        || filesystem_identity(&authorization.filesystem_policy.workspace_directory, pinned_workspace)?
            != authorization.working_directory_identity
        || filesystem_identity(
            &authorization.filesystem_policy.workspace_directory,
            &open_directory_without_replacement(&authorization.filesystem_policy.workspace_directory)?,
        )? != authorization.working_directory_identity
    {
        return Err(CommandError::InvalidAuthorization(
            "approved working directory identity changed".into(),
        ));
    }

    Ok(())
}

pub(super) fn open_executable_without_replacement(path: &Path) -> Result<std::fs::File, CommandError> {
    filesystem::open_file_nofollow_read(path).map_err(|error| CommandError::InvalidAuthorization(error.to_string()))
}

pub(super) fn open_directory_without_replacement(path: &Path) -> Result<std::fs::File, CommandError> {
    filesystem::open_directory_nofollow(path).map_err(|error| CommandError::InvalidAuthorization(error.to_string()))
}

pub(super) fn resolve_trusted_executable(
    executable: &OsStr,
    trusted_search_directories: &[PathBuf],
    workspace_directory: &Path,
) -> Result<PathBuf, CommandError> {
    let executable_path = Path::new(executable);
    let canonical_search_directories: Vec<_> = trusted_search_directories
        .iter()
        .filter_map(|directory| std::fs::canonicalize(directory).ok())
        .collect();

    let is_trusted_path = |path: &Path| {
        canonical_search_directories
            .iter()
            .any(|directory| path.starts_with(directory))
    };
    let resolve_candidate = |candidate: &Path| {
        std::fs::canonicalize(candidate)
            .ok()
            .filter(|path| is_executable_file(path))
    };

    if executable_path.components().count() > 1 || executable_path.is_absolute() {
        let candidate = workspace_directory.join(executable_path);
        return resolve_candidate(&candidate)
            .filter(|path| path.starts_with(workspace_directory) || is_trusted_path(path))
            .ok_or_else(|| {
                CommandError::InvalidAuthorization(
                    "explicit executable is outside the authorized directories or is not executable".into(),
                )
            });
    }

    for directory in trusted_search_directories {
        let candidate = directory.join(executable);

        if let Some(path) = resolve_candidate(&candidate).filter(|path| is_trusted_path(path)) {
            return Ok(path);
        }

        #[cfg(windows)]
        if candidate.extension().is_none()
            && let Some(path) = resolve_candidate(&candidate.with_extension("exe")).filter(|path| is_trusted_path(path))
        {
            return Ok(path);
        }
    }
    Err(CommandError::InvalidAuthorization(
        "executable was not found in the trusted PATH".into(),
    ))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };

    if !metadata.is_file() {
        return false;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }

    #[cfg(not(unix))]
    true
}
