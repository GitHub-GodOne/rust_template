use axum::{http::StatusCode, response::IntoResponse};
use loco_rs::{model::ModelError, Error};
use sea_orm::DbErr;

use crate::responses;

pub type ApiResult<T> = std::result::Result<T, ApiError>;

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: String,
}

impl ApiError {
    #[must_use]
    pub const fn status_code(&self) -> u16 {
        self.status.as_u16()
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            code: "UNAUTHORIZED",
            message: message.into(),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "BAD_REQUEST",
            message: message.into(),
        }
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "FORBIDDEN",
            message: message.into(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code: "NOT_FOUND",
            message: message.into(),
        }
    }

    /// Replaces the generic error code with a machine-readable one that
    /// clients can branch on.
    #[must_use]
    pub const fn with_code(mut self, code: &'static str) -> Self {
        self.code = code;
        self
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            code: "INTERNAL_ERROR",
            message: message.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        responses::error(self.status, self.code, &self.message)
    }
}

impl From<Error> for ApiError {
    fn from(err: Error) -> Self {
        tracing::error!(
            trace_id = crate::middleware::access_log::request_id()
                .as_deref()
                .unwrap_or("-"),
            error = err.to_string(),
            "request failed"
        );
        Self::internal("request failed")
    }
}

impl From<ModelError> for ApiError {
    fn from(err: ModelError) -> Self {
        match err {
            ModelError::EntityNotFound => Self::bad_request("entity not found"),
            ModelError::EntityAlreadyExists => Self::bad_request("entity already exists"),
            _ => {
                tracing::error!(
                    trace_id = crate::middleware::access_log::request_id()
                        .as_deref()
                        .unwrap_or("-"),
                    error = err.to_string(),
                    "model operation failed"
                );
                Self::internal("model operation failed")
            }
        }
    }
}

impl From<DbErr> for ApiError {
    fn from(err: DbErr) -> Self {
        tracing::error!(
            trace_id = crate::middleware::access_log::request_id()
                .as_deref()
                .unwrap_or("-"),
            error = err.to_string(),
            "database operation failed"
        );
        Self::internal("database operation failed")
    }
}
