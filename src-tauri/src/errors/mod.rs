//! Unified application error type.
//!
//! Every Tauri command returns `Result<T, AppError>`. The error serializes to
//! `{ "code": "...", "message": "..." }` so the frontend can branch on a
//! stable machine-readable code and show a human-readable message.

use serde::ser::{Serialize, SerializeStruct, Serializer};

/// Machine-readable error categories exposed to the frontend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Database,
    Io,
    Path,
    Migration,
    InvalidInput,
    NotImplemented,
    Serialization,
    Internal,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::Database => "database_error",
            ErrorCode::Io => "io_error",
            ErrorCode::Path => "path_error",
            ErrorCode::Migration => "migration_error",
            ErrorCode::InvalidInput => "invalid_input",
            ErrorCode::NotImplemented => "not_implemented",
            ErrorCode::Serialization => "serialization_error",
            ErrorCode::Internal => "internal_error",
        }
    }
}

/// Application-level error returned by services and commands.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("数据库错误：{0}")]
    Database(#[from] rusqlite::Error),

    #[error("文件系统错误：{0}")]
    Io(#[from] std::io::Error),

    #[error("路径解析失败：{0}")]
    Path(String),

    #[error("数据库迁移失败：{0}")]
    Migration(String),

    #[error("无效的请求参数：{0}")]
    InvalidInput(String),

    #[error("尚未实现：{0}")]
    NotImplemented(String),

    #[error("序列化错误：{0}")]
    Serialization(#[from] serde_json::Error),

    #[error("内部错误：{0}")]
    Internal(String),
}

impl AppError {
    pub fn code(&self) -> ErrorCode {
        match self {
            AppError::Database(_) => ErrorCode::Database,
            AppError::Io(_) => ErrorCode::Io,
            AppError::Path(_) => ErrorCode::Path,
            AppError::Migration(_) => ErrorCode::Migration,
            AppError::InvalidInput(_) => ErrorCode::InvalidInput,
            AppError::NotImplemented(_) => ErrorCode::NotImplemented,
            AppError::Serialization(_) => ErrorCode::Serialization,
            AppError::Internal(_) => ErrorCode::Internal,
        }
    }
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("code", self.code().as_str())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_code_and_message() {
        let error = AppError::InvalidInput("bad".into());
        let json = serde_json::to_value(&error).expect("serialize");
        assert_eq!(json["code"], "invalid_input");
        assert!(json["message"].as_str().unwrap_or("").contains("bad"));
    }

    #[test]
    fn not_implemented_has_stable_code() {
        assert_eq!(
            AppError::NotImplemented("later".into()).code().as_str(),
            "not_implemented"
        );
    }
}
