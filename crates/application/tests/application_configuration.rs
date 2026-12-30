use application::{
    APPLICATION_CONFIGURATION_FILE_NAME, ApplicationConfiguration, validate_application_configuration_value,
};
use serde_json::Value;
use std::fs;
use tempfile::tempdir;
use tokio::test as async_test;

#[test]
fn accepts_string_and_number_application_configuration_values() {
    assert!(validate_application_configuration_value(Value::from("en")).is_ok());
    assert!(validate_application_configuration_value(Value::from(1.25)).is_ok());
}

#[test]
fn rejects_other_application_configuration_value_types() {
    assert!(validate_application_configuration_value(Value::Bool(true)).is_err());
    assert!(validate_application_configuration_value(Value::Null).is_err());
}

#[async_test]
async fn configuration_reads_existing_structured_values_but_enforces_scalar_updates() {
    let directory = tempdir().unwrap();
    fs::write(
        directory.path().join(APPLICATION_CONFIGURATION_FILE_NAME),
        "enabled: true\n",
    )
    .unwrap();
    let configuration = ApplicationConfiguration::open(directory.path()).await.unwrap();
    assert_eq!(configuration.get("enabled").await.unwrap(), true);
    assert!(configuration.get("missing").await.unwrap_err().contains("missing"));
    assert!(configuration.set("enabled".into(), Value::Bool(false)).await.is_err());
    configuration
        .set("app.theme".into(), Value::from("black"))
        .await
        .unwrap();
    assert_eq!(configuration.get("app.theme").await.unwrap(), "black");
}
