use rmcp::model::{CallToolResult, ErrorCode};
use std::fmt::{self, Display};
use tonic::{Code, Status};

#[cfg(test)]
mod test;

pub type McpResult = Result<CallToolResult, rmcp::ErrorData>;

const MAX_BACKEND_MESSAGE_CHARS: usize = 500;

/// gRPC codes that warrant a "stopped — do not retry in this prompt" message
/// to the agent. Classification follows AIP-194: only `Unavailable` is retried
/// upstream by `with_retry`; every other variant here surfaces immediately.
///
/// `Debug` yields the machine-readable reason (the variant name).
/// `Display` yields the human-readable guidance.
#[derive(Debug)]
enum AgentSignal {
    BackendUnreachable,
    RateLimited,
    QueryTooExpensive,
    BackendError,
    Conflict,
    AlreadyExists,
    PermissionDenied,
    Unauthenticated,
    Cancelled,
}

impl TryFrom<Code> for AgentSignal {
    type Error = Code;

    fn try_from(code: Code) -> Result<Self, Code> {
        Ok(match code {
            Code::Unavailable => Self::BackendUnreachable,
            Code::ResourceExhausted => Self::RateLimited,
            Code::DeadlineExceeded => Self::QueryTooExpensive,
            Code::Internal => Self::BackendError,
            Code::Aborted => Self::Conflict,
            Code::AlreadyExists => Self::AlreadyExists,
            Code::PermissionDenied => Self::PermissionDenied,
            Code::Unauthenticated => Self::Unauthenticated,
            Code::Cancelled => Self::Cancelled,
            other => return Err(other),
        })
    }
}

impl Display for AgentSignal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BackendUnreachable => write!(
                f,
                "The Sift backend was unreachable. \
                 Do not retry this tool in this prompt. Inform the user that the backend appears to be down."
            ),
            Self::RateLimited => write!(
                f,
                "The Sift backend is rate-limiting requests. \
                 Do not retry this tool in this prompt. Either wait, narrow your query (shorter time \
                 range or more specific filter), or ask the user to refine their request."
            ),
            Self::QueryTooExpensive => write!(
                f,
                "The query exceeded the server's deadline. \
                 Do not retry this tool with the same parameters. Narrow your query (shorter time range, \
                 more specific filter, or smaller limit) before trying again."
            ),
            Self::BackendError => write!(
                f,
                "The Sift backend returned an internal error. \
                 Do not retry this tool in this prompt. Surface this to the user; the issue is on the backend side."
            ),
            Self::Conflict => write!(
                f,
                "The Sift backend reported a conflict (concurrent modification or constraint violation). \
                 Do not retry this tool in this prompt. Surface this to the user so they can resolve the conflicting state."
            ),
            Self::AlreadyExists => write!(
                f,
                "The resource already exists. \
                 Do not retry; the operation cannot succeed as-is. If the user intended to update an existing resource, surface this distinction to them."
            ),
            Self::PermissionDenied => write!(
                f,
                "The caller lacks permission for this operation. \
                 Do not retry; permission will not change within this prompt. Surface this to the user."
            ),
            Self::Unauthenticated => write!(
                f,
                "Authentication is missing or invalid. \
                 Do not retry; the user must re-authenticate. Surface this to the user."
            ),
            Self::Cancelled => write!(
                f,
                "The request was cancelled. \
                 Do not retry; the cancellation is intentional. Surface this to the user."
            ),
        }
    }
}

pub fn from_anyhow(error: anyhow::Error) -> rmcp::ErrorData {
    tracing::warn!(
        grpc_code = ?error.downcast_ref::<Status>().map(Status::code),
        error = %format_args!("{error:#}"),
        "tool call failed"
    );

    if let Some(status) = error.downcast_ref::<Status>()
        && let Ok(signal) = AgentSignal::try_from(status.code())
    {
        let reason = format!("{signal:?}");
        let guidance = signal.to_string();
        let mut data = serde_json::json!({
            "status": "stopped",
            "reason": reason,
            "guidance": guidance,
        });
        let message = match backend_message(status) {
            Some(backend_message) => {
                let message = format!("{guidance} Backend message: {backend_message}");
                data["backend_message"] = backend_message.into();
                message
            }
            None => guidance,
        };
        return rmcp::ErrorData {
            code: ErrorCode::INTERNAL_ERROR,
            message: message.into(),
            data: Some(data),
        };
    }

    let message = format!("{error:?}");
    let mut code = ErrorCode::INTERNAL_ERROR;
    let mut data = None;

    if let Ok(grpc_status) = error.downcast::<Status>() {
        code = from_grpc_code(grpc_status.code());
        if grpc_status.code() == Code::FailedPrecondition {
            data = Some(serde_json::json!({"reason": "FailedPrecondition"}));
        }
    }

    rmcp::ErrorData {
        code,
        message: message.into(),
        data,
    }
}

fn backend_message(status: &Status) -> Option<String> {
    let message = status.message().trim();
    if message.is_empty() {
        return None;
    }
    Some(
        match message.char_indices().nth(MAX_BACKEND_MESSAGE_CHARS) {
            Some((end, _)) => format!("{}…", &message[..end]),
            None => message.to_string(),
        },
    )
}

fn from_grpc_code(code: Code) -> ErrorCode {
    match code {
        Code::InvalidArgument | Code::OutOfRange => ErrorCode::INVALID_PARAMS,
        Code::NotFound => ErrorCode::RESOURCE_NOT_FOUND,
        Code::Unimplemented => ErrorCode::METHOD_NOT_FOUND,
        _ => ErrorCode::INTERNAL_ERROR,
    }
}
