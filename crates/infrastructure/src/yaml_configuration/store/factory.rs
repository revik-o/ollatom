use super::super::YamlConfigurationError;
use super::super::document::read_configuration_document;
use super::coordinator::configuration_coordinator;
use super::{ConfigurationFile, TypedYamlFile, YamlConfigurationStore};
use filesystem::{FilePointer, create_file};
use serde::{Serialize, de::DeserializeOwned};
use std::marker::PhantomData;
use std::path::Path;

pub async fn open_or_create_yaml_configuration_store(
    file_name: impl AsRef<str>,
    directory_path: impl AsRef<Path>,
) -> Result<YamlConfigurationStore, YamlConfigurationError> {
    let file = open_configuration_file(file_name, directory_path).await?;
    read_configuration_document(&file.file_pointer).await?;

    Ok(YamlConfigurationStore { file })
}

pub async fn open_or_create_typed_yaml_file<Configuration>(
    file_name: impl AsRef<str>,
    directory_path: impl AsRef<Path>,
) -> Result<TypedYamlFile<Configuration>, YamlConfigurationError>
where
    Configuration: DeserializeOwned + Serialize + Sync,
{
    Ok(TypedYamlFile {
        file: open_configuration_file(file_name, directory_path).await?,
        configuration_marker: PhantomData,
    })
}

async fn open_configuration_file(
    file_name: impl AsRef<str>,
    directory_path: impl AsRef<Path>,
) -> Result<ConfigurationFile, YamlConfigurationError> {
    let file_name = file_name.as_ref();
    let directory_path = directory_path.as_ref();

    if !filesystem::is_valid_entry_name(file_name)
        || Path::new(file_name).file_name() != Some(std::ffi::OsStr::new(file_name))
    {
        return Err(filesystem::FilesystemError::InvalidFilesystemEntryName {
            entry_name: file_name.to_owned(),
        }
        .into());
    }

    tokio::fs::create_dir_all(directory_path)
        .await
        .map_err(|source| YamlConfigurationError::Coordination {
            path: directory_path.to_owned(),
            source,
        })?;

    let private_directory = directory_path.to_owned();

    tokio::task::spawn_blocking(move || filesystem::restrict_directory_to_current_user(&private_directory))
        .await
        .map_err(|source| YamlConfigurationError::CoordinationTaskFailed {
            path: directory_path.to_owned(),
            source,
        })?
        .map_err(|source| YamlConfigurationError::Coordination {
            path: directory_path.to_owned(),
            source,
        })?;

    let _opened_file = create_file(file_name, directory_path).await?;
    let canonical_parent =
        tokio::fs::canonicalize(directory_path)
            .await
            .map_err(|source| YamlConfigurationError::Coordination {
                path: directory_path.to_owned(),
                source,
            })?;

    let file_path = canonical_parent.join(file_name);
    let lock_file_path = canonical_parent.join(format!("{file_name}.lock"));
    let coordinator = configuration_coordinator(file_path.clone());

    Ok(ConfigurationFile {
        file_pointer: FilePointer::from_path(file_path.clone()),
        file_path,
        lock_file_path,
        coordinator,
    })
}
