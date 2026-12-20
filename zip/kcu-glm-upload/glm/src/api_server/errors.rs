//! 错误处理 — 统一错误类型和错误码
//!
//! 署名: GLM

use crate::core::envelope::Envelope;

/// API 错误类型
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub code: ApiErrorCode,
    pub message: String,
    pub target: String,
}

/// API 错误码 — 对齐设计文档中的错误码表
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiErrorCode {
    BadRequest,
    Unauthorized,
    Forbidden,
    NotFound,
    NeedsConfirmation,
    Duplicate,
    PayloadTooLarge,
    RateLimited,
    InternalError,
    Locked,
    Absent,
    SelfDenied,
    DeniedRemoteTransport,
    DeniedCoreProtectedDirectRead,
    DeniedUncertified,
    DeniedOwnerOnly,
    DeniedDenyAll,
}

impl ApiErrorCode {
    pub fn code(&self) -> &'static str {
        match self {
            ApiErrorCode::BadRequest => "bad_request",
            ApiErrorCode::Unauthorized => "unauthorized",
            ApiErrorCode::Forbidden => "forbidden",
            ApiErrorCode::NotFound => "not_found",
            ApiErrorCode::NeedsConfirmation => "needs_confirmation",
            ApiErrorCode::Duplicate => "duplicate",
            ApiErrorCode::PayloadTooLarge => "payload_too_large",
            ApiErrorCode::RateLimited => "rate_limited",
            ApiErrorCode::InternalError => "internal_error",
            ApiErrorCode::Locked => "locked",
            ApiErrorCode::Absent => "absent",
            ApiErrorCode::SelfDenied => "self_management_denied",
            ApiErrorCode::DeniedRemoteTransport => "denied_remote_transport",
            ApiErrorCode::DeniedCoreProtectedDirectRead => "denied_core_protected_direct_read",
            ApiErrorCode::DeniedUncertified => "denied_uncertified",
            ApiErrorCode::DeniedOwnerOnly => "denied_owner_only",
            ApiErrorCode::DeniedDenyAll => "denied_deny_all",
        }
    }

    pub fn http_status(&self) -> u16 {
        match self {
            ApiErrorCode::BadRequest => 400,
            ApiErrorCode::Unauthorized => 401,
            ApiErrorCode::Forbidden
            | ApiErrorCode::Locked
            | ApiErrorCode::SelfDenied
            | ApiErrorCode::DeniedRemoteTransport
            | ApiErrorCode::DeniedCoreProtectedDirectRead
            | ApiErrorCode::DeniedUncertified
            | ApiErrorCode::DeniedOwnerOnly
            | ApiErrorCode::DeniedDenyAll => 403,
            ApiErrorCode::NotFound | ApiErrorCode::Absent => 404,
            ApiErrorCode::NeedsConfirmation | ApiErrorCode::Duplicate => 409,
            ApiErrorCode::PayloadTooLarge => 413,
            ApiErrorCode::RateLimited => 429,
            ApiErrorCode::InternalError => 500,
        }
    }
}

impl ApiError {
    pub fn new(code: ApiErrorCode, target: &str, message: &str) -> Self {
        Self {
            code,
            message: message.to_string(),
            target: target.to_string(),
        }
    }

    pub fn bad_request(target: &str, msg: &str) -> Self {
        Self::new(ApiErrorCode::BadRequest, target, msg)
    }

    pub fn not_found(target: &str) -> Self {
        Self::new(ApiErrorCode::NotFound, target, "Resource not found")
    }

    pub fn forbidden(target: &str) -> Self {
        Self::new(ApiErrorCode::Forbidden, target, "Insufficient permissions")
    }

    pub fn internal(target: &str, msg: &str) -> Self {
        Self::new(ApiErrorCode::InternalError, target, msg)
    }

    /// 转换为 Envelope 响应
    pub fn to_envelope(&self) -> Envelope {
        Envelope::new(crate::core::envelope::Kind::Response, &self.target)
            .with_error(self.code.code())
    }

    /// 转换为 (HTTP status, Envelope) 元组
    pub fn to_response(&self) -> (u16, Envelope) {
        (self.code.http_status(), self.to_envelope())
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}: {}", self.code.code(), self.target, self.message)
    }
}

impl std::error::Error for ApiError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_codes_have_correct_http_status() {
        assert_eq!(ApiErrorCode::BadRequest.http_status(), 400);
        assert_eq!(ApiErrorCode::Unauthorized.http_status(), 401);
        assert_eq!(ApiErrorCode::Forbidden.http_status(), 403);
        assert_eq!(ApiErrorCode::NotFound.http_status(), 404);
        assert_eq!(ApiErrorCode::NeedsConfirmation.http_status(), 409);
        assert_eq!(ApiErrorCode::PayloadTooLarge.http_status(), 413);
        assert_eq!(ApiErrorCode::RateLimited.http_status(), 429);
        assert_eq!(ApiErrorCode::InternalError.http_status(), 500);
    }

    #[test]
    fn error_codes_have_stable_strings() {
        assert_eq!(ApiErrorCode::BadRequest.code(), "bad_request");
        assert_eq!(ApiErrorCode::NotFound.code(), "not_found");
        assert_eq!(ApiErrorCode::NeedsConfirmation.code(), "needs_confirmation");
        assert_eq!(ApiErrorCode::SelfDenied.code(), "self_management_denied");
    }

    #[test]
    fn error_to_envelope_carries_code() {
        let e = ApiError::not_found("instance.read");
        let env = e.to_envelope();
        assert!(!env.ok());
        assert_eq!(env.error.as_deref(), Some("not_found"));
    }

    #[test]
    fn denied_codes_are_all_403() {
        let denied_codes = [
            ApiErrorCode::Forbidden,
            ApiErrorCode::Locked,
            ApiErrorCode::SelfDenied,
            ApiErrorCode::DeniedRemoteTransport,
            ApiErrorCode::DeniedCoreProtectedDirectRead,
            ApiErrorCode::DeniedUncertified,
            ApiErrorCode::DeniedOwnerOnly,
            ApiErrorCode::DeniedDenyAll,
        ];
        for code in denied_codes {
            assert_eq!(code.http_status(), 403, "{} should be 403", code.code());
        }
    }
}
