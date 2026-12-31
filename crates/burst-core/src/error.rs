use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProblemDetails {
    #[serde(rename = "type")]
    pub error_type: String,
    pub title: String,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<ValidationError>,
}

#[derive(Debug, Serialize)]
pub struct ValidationError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}

impl ProblemDetails {
    pub fn bad_request(detail: impl Into<String>) -> Self {
        Self {
            error_type: "urn:burst:error:bad-request".into(),
            title: "Bad Request".into(),
            status: 400,
            detail: Some(detail.into()),
            instance: None,
            errors: Vec::new(),
        }
    }

    pub fn validation(errors: Vec<ValidationError>) -> Self {
        Self {
            error_type: "urn:burst:error:validation".into(),
            title: "Validation Error".into(),
            status: 400,
            detail: Some("One or more fields failed validation".into()),
            instance: None,
            errors,
        }
    }

    pub fn unauthorized() -> Self {
        Self {
            error_type: "urn:burst:error:unauthorized".into(),
            title: "Unauthorized".into(),
            status: 401,
            detail: Some("Missing or invalid authentication".into()),
            instance: None,
            errors: Vec::new(),
        }
    }

    /// A sign-in refused, saying nothing about which part of it was wrong.
    pub fn invalid_credentials() -> Self {
        Self {
            error_type: "urn:burst:error:invalid-credentials".into(),
            title: "Unauthorized".into(),
            status: 401,
            detail: Some("Invalid username or password".into()),
            instance: None,
            errors: Vec::new(),
        }
    }

    pub fn too_many_requests(detail: impl Into<String>) -> Self {
        Self {
            error_type: "urn:burst:error:rate-limited".into(),
            title: "Too Many Requests".into(),
            status: 429,
            detail: Some(detail.into()),
            instance: None,
            errors: Vec::new(),
        }
    }

    pub fn forbidden() -> Self {
        Self {
            error_type: "urn:burst:error:forbidden".into(),
            title: "Forbidden".into(),
            status: 403,
            detail: Some("Insufficient permissions".into()),
            instance: None,
            errors: Vec::new(),
        }
    }

    /// An identity the identity provider vouches for, refused because it holds
    /// none of the groups the instance requires.
    pub fn not_in_required_group() -> Self {
        Self {
            error_type: "urn:burst:error:not-in-required-group".into(),
            title: "Not in a required group".into(),
            status: 403,
            detail: Some(
                "Your account is not in a group allowed to use this instance. Ask your \
                 administrator for access."
                    .into(),
            ),
            instance: None,
            errors: Vec::new(),
        }
    }

    pub fn not_found(resource: &str) -> Self {
        Self {
            error_type: "urn:burst:error:not-found".into(),
            title: "Not Found".into(),
            status: 404,
            detail: Some(format!("{resource} not found")),
            instance: None,
            errors: Vec::new(),
        }
    }

    pub fn payload_too_large(detail: impl Into<String>) -> Self {
        Self {
            error_type: "urn:burst:error:payload-too-large".into(),
            title: "Payload Too Large".into(),
            status: 413,
            detail: Some(detail.into()),
            instance: None,
            errors: Vec::new(),
        }
    }

    pub fn conflict(detail: impl Into<String>) -> Self {
        Self {
            error_type: "urn:burst:error:conflict".into(),
            title: "Conflict".into(),
            status: 409,
            detail: Some(detail.into()),
            instance: None,
            errors: Vec::new(),
        }
    }

    pub fn internal_error() -> Self {
        Self {
            error_type: "urn:burst:error:internal-error".into(),
            title: "Internal Server Error".into(),
            status: 500,
            detail: None,
            instance: None,
            errors: Vec::new(),
        }
    }
}
