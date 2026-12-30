use crate::{InfrastructureError, InfrastructureErrorKind, InfrastructureResult};
use filesystem::{open_or_create_owner_only_file, restrict_directory_to_current_user};
use std::path::Path;
use tokio::fs;

pub(super) async fn prepare_database_directory(database_file_path: &Path) -> InfrastructureResult<()> {
    if database_file_path.as_os_str().is_empty() || !database_file_path.is_absolute() {
        return Err(InfrastructureError::new(
            InfrastructureErrorKind::InvalidDatabaseFilePath,
            format!(
                "SQLite database path '{}' must be an absolute file path",
                database_file_path.display()
            ),
        ));
    }

    if fs::metadata(database_file_path)
        .await
        .is_ok_and(|metadata| metadata.is_dir())
    {
        return Err(InfrastructureError::new(
            InfrastructureErrorKind::DatabasePathPointsToDirectory,
            format!(
                "SQLite database path '{}' points to a directory",
                database_file_path.display()
            ),
        ));
    }

    let parent_directory_path = database_file_path.parent().ok_or_else(|| {
        InfrastructureError::new(
            InfrastructureErrorKind::InvalidDatabaseFilePath,
            format!(
                "SQLite database path '{}' has no parent directory",
                database_file_path.display()
            ),
        )
    })?;

    fs::create_dir_all(parent_directory_path).await.map_err(|source| {
        InfrastructureError::from_database_error(
            InfrastructureErrorKind::DatabaseConfigurationFailed,
            "failed to create SQLite database directory",
            source,
        )
    })
}

pub(super) fn prepare_private_database_location(database_file_path: &Path) -> InfrastructureResult<()> {
    let database_directory_path = database_file_path.parent().ok_or_else(|| {
        InfrastructureError::new(
            InfrastructureErrorKind::InvalidDatabaseFilePath,
            "SQLite database path has no parent directory",
        )
    })?;
    restrict_directory_to_current_user(database_directory_path).map_err(|source| {
        InfrastructureError::from_database_error(
            InfrastructureErrorKind::DatabaseConfigurationFailed,
            "failed to restrict SQLite database directory access",
            source,
        )
    })?;

    open_or_create_owner_only_file(database_file_path).map_err(|source| {
        InfrastructureError::from_database_error(
            InfrastructureErrorKind::DatabaseConfigurationFailed,
            "failed to open or restrict SQLite database file access",
            source,
        )
    })?;

    Ok(())
}
