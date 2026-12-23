use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use segfight_core::Problem;
use serde::Serialize;

/// What a request gets when it fails. The message is for the player.
#[derive(Debug)]
pub struct Error {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub problems: Vec<Problem>,
}

impl Error {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Error {
        Error {
            status,
            code,
            message: message.into(),
            problems: Vec::new(),
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Error {
        Error::new(StatusCode::BAD_REQUEST, "bad_request", message)
    }

    pub fn not_found(message: impl Into<String>) -> Error {
        Error::new(StatusCode::NOT_FOUND, "not_found", message)
    }

    pub fn too_many(message: impl Into<String>) -> Error {
        Error::new(StatusCode::TOO_MANY_REQUESTS, "too_many", message)
    }

    pub fn internal() -> Error {
        Error::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Something went wrong on the server. Try again in a moment.",
        )
    }

    pub fn github(what: &str) -> Error {
        eprintln!("GitHub: {what}");
        Error::github_unavailable()
    }

    pub fn github_unavailable() -> Error {
        Error::new(
            StatusCode::BAD_GATEWAY,
            "github_unavailable",
            "GitHub did not answer as it should. Try signing in again in a moment.",
        )
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Error {
        eprintln!("database: {error}");
        Error::internal()
    }
}

#[derive(Serialize)]
struct Body {
    error: Inner,
}

#[derive(Serialize)]
struct Inner {
    code: &'static str,
    message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    problems: Vec<Line>,
}

#[derive(Serialize)]
struct Line {
    /// Counted from 1; left out for the warrior as a whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<u32>,
    message: String,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let problems = self.problems.into_iter().map(|problem| Line {
            line: (problem.line > 0).then_some(problem.line),
            message: problem.message,
        });
        let error = Inner {
            code: self.code,
            message: self.message,
            problems: problems.collect(),
        };
        (self.status, Json(Body { error })).into_response()
    }
}
