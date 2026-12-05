use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use thiserror::Error;

fn io_message(error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::InvalidData && error.to_string() == "Invalid checksum" {
        return "压缩包校验失败：文件可能已损坏、下载不完整，或资源包经过混淆/加密保护".to_string();
    }
    if error.kind() == std::io::ErrorKind::UnexpectedEof {
        return "文件意外结束：压缩包可能不完整".to_string();
    }
    error.to_string()
}

/// Unified error type for `rpc-core`.
#[derive(Debug, Error)]
pub enum RpcError {
    #[error("{0}")]
    InvalidPack(String),

    #[error("文件不存在: {0}")]
    FileNotFound(String),

    #[error("未知的目标版本 '{0}'")]
    UnsupportedTarget(String),

    #[error("操作已取消")]
    Cancelled,

    #[error("{0}")]
    InvalidOperation(String),

    #[error("JSON 解析错误: {0}")]
    Json(#[from] serde_json::Error),

    #[error("IO 错误: {}", io_message(.0))]
    Io(#[from] std::io::Error),

    #[error("ZIP 处理错误: {0}")]
    Zip(#[from] zip::result::ZipError),
}

impl RpcError {
    pub fn protection_notice(&self) -> Option<&'static str> {
        match self {
            RpcError::Io(error)
                if error.kind() == std::io::ErrorKind::InvalidData
                    && error.to_string() == "Invalid checksum" =>
            {
                Some("此资源包为混淆包，请联系作者亲自解决。")
            }
            RpcError::Zip(zip::result::ZipError::InvalidArchive(message))
                if message.contains("Invalid CDFH offset in EOCD")
                    || message.contains("Invalid local file header")
                    || message.contains("Invalid checksum") =>
            {
                Some("此资源包为混淆包，请联系作者亲自解决。")
            }
            RpcError::Zip(zip::result::ZipError::UnsupportedArchive(message))
                if message.contains("Password")
                    || message.contains("password")
                    || message.contains("encrypt") =>
            {
                Some("此资源包为加密包，请联系作者亲自解决。")
            }
            RpcError::Zip(zip::result::ZipError::InvalidPassword) => {
                Some("此资源包为加密包，请联系作者亲自解决。")
            }
            _ => None,
        }
    }
}

pub type RpcResult<T> = Result<T, RpcError>;

/// Cooperative cancellation token shared across engine stages and GUI tasks.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn check(&self) -> RpcResult<()> {
        if self.is_cancelled() {
            Err(RpcError::Cancelled)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localizes_archive_checksum_errors() {
        let error = RpcError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Invalid checksum",
        ));
        assert_eq!(
            error.to_string(),
            "IO 错误: 压缩包校验失败：文件可能已损坏、下载不完整，或资源包经过混淆/加密保护"
        );
    }

    #[test]
    fn keeps_unrelated_io_messages() {
        let error = RpcError::Io(std::io::Error::new(std::io::ErrorKind::Other, "disk full"));
        assert_eq!(error.to_string(), "IO 错误: disk full");
    }

    #[test]
    fn identifies_protected_packs() {
        let obfuscated = RpcError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Invalid checksum",
        ));
        assert_eq!(
            obfuscated.protection_notice(),
            Some("此资源包为混淆包，请联系作者亲自解决。")
        );

        let encrypted = RpcError::Zip(zip::result::ZipError::UnsupportedArchive(
            "Password required to decrypt file",
        ));
        assert_eq!(
            encrypted.protection_notice(),
            Some("此资源包为加密包，请联系作者亲自解决。")
        );

        let broken_offset = RpcError::Zip(zip::result::ZipError::InvalidArchive(
            "Invalid CDFH offset in EOCD".into(),
        ));
        assert_eq!(
            broken_offset.protection_notice(),
            Some("此资源包为混淆包，请联系作者亲自解决。")
        );

        let unrelated = RpcError::Io(std::io::Error::new(std::io::ErrorKind::Other, "disk full"));
        assert_eq!(unrelated.protection_notice(), None);
    }
}
