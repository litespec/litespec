//! Block and version types.

use block_bridge::BlockId;

/// A file block with its version (the read-repair winner selector).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VersionedBlock {
    /// The block id.
    pub id: BlockId,
    /// The block version.
    pub version: u64,
}
