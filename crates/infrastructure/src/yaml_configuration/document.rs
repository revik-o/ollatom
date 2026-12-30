use super::YamlConfigurationError;
use filesystem::FilePointer;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use serde_saphyr::from_str as from_yaml_str;
use serde_saphyr::to_string as to_yaml_string;
use std::path::Path;

pub(super) const MAXIMUM_CONFIGURATION_BYTES: u64 = 16 * 1024 * 1024;

pub(super) fn serialize_yaml_configuration<Configuration>(
    configuration: &Configuration,
    file_path: &Path,
) -> Result<String, YamlConfigurationError>
where
    Configuration: Serialize,
{
    to_yaml_string(configuration).map_err(|source| YamlConfigurationError::YamlSerialization {
        path: file_path.to_owned(),
        source: Box::new(source),
    })
}

pub(super) fn deserialize_configuration_document(
    configuration_contents: &str,
    file_path: &Path,
) -> Result<Value, YamlConfigurationError> {
    let configuration_document = deserialize_yaml_configuration(configuration_contents, file_path)?;
    validate_configuration_document_root(&configuration_document, file_path)?;

    Ok(configuration_document)
}

pub(super) async fn read_configuration_document(file_pointer: &FilePointer) -> Result<Value, YamlConfigurationError> {
    let configuration_contents = file_pointer.read_text_bounded(MAXIMUM_CONFIGURATION_BYTES).await?;

    if configuration_contents.trim().is_empty() {
        return Ok(Value::Object(Map::new()));
    }

    deserialize_configuration_document(&configuration_contents, file_pointer.path())
}

pub(super) fn serialize_configuration_document(
    configuration_document: &Value,
    file_path: &Path,
) -> Result<String, YamlConfigurationError> {
    serialize_yaml_configuration(configuration_document, file_path)
}

pub(super) fn deserialize_yaml_configuration<Configuration>(
    configuration_contents: &str,
    file_path: &Path,
) -> Result<Configuration, YamlConfigurationError>
where
    Configuration: DeserializeOwned,
{
    from_yaml_str(configuration_contents).map_err(|source| YamlConfigurationError::YamlDeserialization {
        path: file_path.to_owned(),
        source: Box::new(source),
    })
}

pub(super) fn validate_configuration_document_root(
    configuration_document: &Value,
    file_path: &Path,
) -> Result<(), YamlConfigurationError> {
    if configuration_document.is_null() || configuration_document.is_object() {
        return Ok(());
    }

    Err(YamlConfigurationError::YamlRootIsNotMapping {
        path: file_path.to_owned(),
    })
}

pub(super) fn validate_configuration_key(configuration_key: &str) -> Result<(), YamlConfigurationError> {
    if configuration_key.is_empty()
        || configuration_key
            .split('.')
            .any(|configuration_key_segment| configuration_key_segment.trim().is_empty())
    {
        return Err(YamlConfigurationError::InvalidYamlConfigurationKey {
            configuration_key: configuration_key.to_owned(),
        });
    }

    Ok(())
}

pub(super) fn add_value_to_configuration_document(
    configuration_document: &mut Value,
    configuration_key: &str,
    configuration_value: Value,
) -> Result<(), YamlConfigurationError> {
    if configuration_document.is_null() {
        *configuration_document = Value::Object(Map::new());
    }

    let configuration_key_segments = configuration_key.split('.').collect::<Vec<_>>();

    let (final_configuration_key_segment, parent_configuration_key_segments) = configuration_key_segments
        .split_last()
        .expect("validated configuration keys always contain a segment");

    let mut current_configuration_value = configuration_document;

    for configuration_key_segment in parent_configuration_key_segments {
        let current_configuration_mapping = current_configuration_value.as_object_mut().ok_or_else(|| {
            YamlConfigurationError::YamlConfigurationKeyConflict {
                configuration_key: configuration_key.to_owned(),
            }
        })?;

        current_configuration_value = current_configuration_mapping
            .entry((*configuration_key_segment).to_owned())
            .or_insert_with(|| Value::Object(Map::new()));

        if !current_configuration_value.is_object() {
            return Err(YamlConfigurationError::YamlConfigurationKeyConflict {
                configuration_key: configuration_key.to_owned(),
            });
        }
    }

    current_configuration_value
        .as_object_mut()
        .ok_or_else(|| YamlConfigurationError::YamlConfigurationKeyConflict {
            configuration_key: configuration_key.to_owned(),
        })?
        .insert((*final_configuration_key_segment).to_owned(), configuration_value);
    Ok(())
}

pub(super) fn read_value_from_configuration_document(
    configuration_document: &Value,
    configuration_key: &str,
) -> Option<Value> {
    configuration_key
        .split('.')
        .try_fold(configuration_document, |current_value, key_segment| {
            current_value.as_object()?.get(key_segment)
        })
        .cloned()
}
