use crate::{InfrastructureError, InfrastructureErrorKind, InfrastructureResult};
use sqlx::{Error as SqliteError, error::ErrorKind};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

pub(crate) fn database_operation_error(operation: &str, source: SqliteError) -> InfrastructureError {
    let error_kind = match &source {
        SqliteError::Database(database_error) if database_error.code().as_deref() == Some("1811") => {
            match database_error.message() {
                "invalid action status transition" | "action status event sequence must be contiguous" => {
                    InfrastructureErrorKind::InvalidLlmActionStatusTransition
                }
                "LLM reply target must be an active user message in the same chat"
                | "actions require an active in-progress LLM message"
                | "status events require an active in-progress parent message"
                | "LLM messages cannot finish with incomplete action records"
                | "messages cannot be deprecated with unfinished actions"
                | "terminal LLM message state is immutable"
                | "deprecated LLM messages cannot be in progress"
                | "attachments require a user message" => InfrastructureErrorKind::InvalidMessageOperation,
                _ => InfrastructureErrorKind::DatabaseConstraintViolation,
            }
        }
        SqliteError::Database(database_error)
            if matches!(
                database_error.kind(),
                ErrorKind::UniqueViolation
                    | ErrorKind::ForeignKeyViolation
                    | ErrorKind::NotNullViolation
                    | ErrorKind::CheckViolation
            ) =>
        {
            InfrastructureErrorKind::DatabaseConstraintViolation
        }
        _ => InfrastructureErrorKind::DatabaseOperationFailed,
    };

    InfrastructureError::from_database_error(error_kind, operation, source)
}

pub(crate) fn format_timestamp(timestamp: OffsetDateTime) -> InfrastructureResult<String> {
    timestamp.format(&Rfc3339).map_err(|source| {
        InfrastructureError::new(
            InfrastructureErrorKind::DatabaseOperationFailed,
            format!("failed to format UTC timestamp: {source}"),
        )
    })
}

pub(crate) fn parse_timestamp(timestamp: &str) -> InfrastructureResult<OffsetDateTime> {
    OffsetDateTime::parse(timestamp, &Rfc3339).map_err(|source| {
        InfrastructureError::from_database_error(
            InfrastructureErrorKind::CorruptDatabaseValue,
            "failed to parse stored UTC timestamp",
            source,
        )
    })
}

pub(crate) fn parse_optional_timestamp(timestamp: Option<String>) -> InfrastructureResult<Option<OffsetDateTime>> {
    timestamp.as_deref().map(parse_timestamp).transpose()
}

pub(crate) fn validate_nonblank_value(field_name: &str, field_value: &str) -> InfrastructureResult<()> {
    if field_value.trim().is_empty() {
        return Err(InfrastructureError::new(
            InfrastructureErrorKind::EntityValidationFailed,
            format!("{field_name} must not be blank"),
        ));
    }

    Ok(())
}

pub(crate) fn validate_usage_percentage(field_name: &str, usage_percentage: u8) -> InfrastructureResult<()> {
    if usage_percentage > 100 {
        return Err(InfrastructureError::new(
            InfrastructureErrorKind::EntityValidationFailed,
            format!("{field_name} must be between 0 and 100"),
        ));
    }

    Ok(())
}
