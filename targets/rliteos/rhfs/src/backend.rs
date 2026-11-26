//! Backend wiring: re-exports the block-bridge surface plus a tier-tagged
//! handle pair used by the placement layer.

pub use block_bridge::{BlockBackend, BlockError, BlockId, BlockResult, Tier};
