use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use thiserror::Error;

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

    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("ZIP 处理错误: {0}")]
    Zip(#[from] zip::result::ZipError),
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
