use application::validate_application_configuration_value;
use serde_json::Value;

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

#[tokio::test]
async fn configuration_reads_existing_structured_values_but_enforces_scalar_updates() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join(application::APPLICATION_CONFIGURATION_FILE_NAME),
        "enabled: true\n",
    )
    .unwrap();
    let configuration = application::ApplicationConfiguration::open(directory.path())
        .await
        .unwrap();
    assert_eq!(configuration.get("enabled").await.unwrap(), true);
    assert!(configuration.get("missing").await.unwrap_err().contains("missing"));
    assert!(configuration.set("enabled".into(), Value::Bool(false)).await.is_err());
    configuration
        .set("app.theme".into(), Value::from("black"))
        .await
        .unwrap();
    assert_eq!(configuration.get("app.theme").await.unwrap(), "black");
}
