//! Shared HAL error codes (`REQ_hal_resources_001`: all fallible operations
//! return `Result`).

/// Errors returned by HAL subsystems and driver-facing resource access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HalError {
    /// The device is not ready (not initialized or busy).
    NotReady,
    /// An argument violates the operation's precondition (e.g. a past deadline).
    InvalidArg,
    /// A non-blocking operation would block; retry later.
    WouldBlock,
    /// The resource is not available (unmapped region, unknown IRQ).
    Unavailable,
}

/// Result alias used by every fallible HAL operation.
pub type HalResult<T> = Result<T, HalError>;
