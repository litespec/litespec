//! Path normalization (`REQ_vfs_path_001`): `.` and duplicate separators are
//! resolved, `..` pops one component, before lookup.

use alloc::string::String;
use alloc::vec::Vec;

/// Normalize a path: collapse `//`, resolve `.`, and pop `..`.
pub fn normalize(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for comp in path.split('/') {
        match comp {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    let mut joined = String::from("/");
    joined.push_str(&out.join("/"));
    joined
}
