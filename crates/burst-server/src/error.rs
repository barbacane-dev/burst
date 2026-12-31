use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use burst_core::error::ProblemDetails;

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let problem = match &self {
            ApiError::NotFound(resource) => ProblemDetails::not_found(resource),
            ApiError::Unauthorized => ProblemDetails::unauthorized(),
            ApiError::InvalidCredentials => ProblemDetails::invalid_credentials(),
            ApiError::InvalidSetupToken => ProblemDetails {
                detail: Some("Invalid setup token".into()),
                ..ProblemDetails::invalid_credentials()
            },
            ApiError::InvalidInvitation => ProblemDetails {
                detail: Some("Invalid, used or expired invitation".into()),
                ..ProblemDetails::invalid_credentials()
            },
            ApiError::TooManyRequests { detail, .. } => {
                ProblemDetails::too_many_requests(detail.as_str())
            }
            ApiError::Forbidden => ProblemDetails::forbidden(),
            ApiError::NotInRequiredGroup => ProblemDetails::not_in_required_group(),
            ApiError::WrongPassword => ProblemDetails {
                detail: Some("The current password is wrong".into()),
                ..ProblemDetails::forbidden()
            },
            ApiError::BadRequest(msg) => ProblemDetails::bad_request(msg.as_str()),
            ApiError::Conflict(msg) => ProblemDetails::conflict(msg.as_str()),
            ApiError::PayloadTooLarge(msg) => ProblemDetails::payload_too_large(msg.as_str()),
            ApiError::Internal(msg) => {
                tracing::error!("internal error: {msg}");
                ProblemDetails::internal_error()
            }
        };

        let status =
            StatusCode::from_u16(problem.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);

        let mut response = (
            status,
            [("content-type", "application/problem+json")],
            serde_json::to_string(&problem).unwrap_or_default(),
        )
            .into_response();
        if let ApiError::TooManyRequests {
            retry_after_secs, ..
        } = self
        {
            response
                .headers_mut()
                .insert(axum::http::header::RETRY_AFTER, retry_after_secs.into());
        }
        response
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("unauthorized")]
    Unauthorized,
    /// A sign-in with a wrong username or password, or for an account that
    /// cannot sign in with one.
    #[error("invalid credentials")]
    InvalidCredentials,
    /// A first-run bootstrap with a wrong setup token.
    #[error("invalid setup token")]
    InvalidSetupToken,
    /// An invitation token that names no invitation still usable.
    #[error("invalid invitation")]
    InvalidInvitation,
    #[error("too many requests: {detail}")]
    TooManyRequests {
        detail: String,
        retry_after_secs: u64,
    },
    #[error("forbidden")]
    Forbidden,
    /// An identity provider's identity that holds none of `auth.required_groups`.
    #[error("not in a required group")]
    NotInRequiredGroup,
    /// A signed-in user's current password, given to change it, is wrong.
    /// `403`, not `401`: the access token is fine.
    #[error("wrong password")]
    WrongPassword,
    #[error("bad request: {0}")]
    BadRequest(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("payload too large: {0}")]
    PayloadTooLarge(String),
    #[error("internal error: {0}")]
    Internal(String),
}

impl ApiError {
    /// A multipart read error: a field or the whole form past its read limit
    /// answers `413`, anything else `400`.
    pub fn from_multipart(context: &str, error: multer::Error) -> Self {
        match error {
            multer::Error::FieldSizeExceeded { limit, field_name } => {
                ApiError::PayloadTooLarge(format!(
                    "the {} field exceeds {limit} bytes",
                    field_name.as_deref().unwrap_or("unnamed")
                ))
            }
            multer::Error::StreamSizeExceeded { limit } => {
                ApiError::PayloadTooLarge(format!("the request body exceeds {limit} bytes"))
            }
            error => ApiError::BadRequest(format!("{context}: {error}")),
        }
    }

    /// An error from reading a body with a limit: past the limit answers
    /// `413`, anything else `400`.
    pub fn from_body_read(context: &str, error: axum::Error) -> Self {
        let mut source: Option<&(dyn std::error::Error + 'static)> = Some(&error);
        while let Some(e) = source {
            if e.is::<http_body_util::LengthLimitError>() {
                return ApiError::PayloadTooLarge(format!("{context}: {e}"));
            }
            source = e.source();
        }
        ApiError::BadRequest(format!("{context}: {error}"))
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        if let sqlx::Error::Database(ref db_err) = err {
            match db_err.code().as_deref() {
                // Unique constraint violation
                Some("23505") => return ApiError::Conflict("resource already exists".into()),
                // Foreign key violation
                Some("23503") => {
                    return ApiError::BadRequest("referenced resource does not exist".into());
                }
                // Check constraint violation
                Some("23514") => return ApiError::BadRequest("value violates constraint".into()),
                // Not-null violation
                Some("23502") => return ApiError::BadRequest("required field is missing".into()),
                _ => {}
            }
        }
        tracing::error!(error = %err, "unhandled database error");
        ApiError::Internal("database error".into())
    }
}
