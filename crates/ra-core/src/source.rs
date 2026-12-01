use thiserror::Error;

use crate::model::SystemSnapshot;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("failed to read system memory metrics: {0}")]
    SystemMetrics(String),
    #[error("failed to enumerate processes: {0}")]
    ProcessEnumeration(String),
}

pub trait ProcessSource {
    fn sample(&mut self) -> Result<SystemSnapshot, PlatformError>;
}
