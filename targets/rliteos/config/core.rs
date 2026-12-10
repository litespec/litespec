//! The daemon's configuration layer: the
//! virthub.toml key set with the reference defaults, parsed by a minimal
//! no_std TOML-subset reader — the model-level twin of VirthubConfig; the
//! file bytes arrive through the libc layer's read path over the VFS.
#![no_std]

/// The vector-width probe: the VNNI/AVX-512 capability
/// flags and the kernel variant's selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VectorCaps {
    pub vnni: bool,
    pub avx512: bool,
}

/// The probe: the flags come from the boot data (the model passes them in).
pub fn detect_vector_width(vnni: bool, avx512: bool) -> VectorCaps {
    VectorCaps { vnni, avx512 }
}

/// The kernel variant's selection: the VNNI variant beats the baseline; the
/// AVX-512 without the VNNI keeps the baseline's pure-rust form.
pub fn select_kernel(caps: &VectorCaps) -> &'static str {
    if caps.vnni {
        "vnni"
    } else {
        "baseline"
    }
}

/// The configuration the daemon consumes (the reference's virthub.toml keys
/// the plan and the census exercise).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub control_socket: &'static str,
    pub data_bind_addr: &'static str,
    pub staging_num_pages: u64,
    pub huge_page_size: u64,
    pub io_uring_enabled: bool,
    pub memlock_limit: u64,
    pub prefetch_window: u64,
}

impl Config {
    /// The reference defaults (the daemon's conf/virthub.toml).
    pub fn defaults() -> Self {
        Self {
            control_socket: "/tmp/virthub_control.sock",
            data_bind_addr: "0.0.0.0:19001",
            staging_num_pages: 16,
            huge_page_size: 2 * 1024 * 1024,
            io_uring_enabled: true,
            memlock_limit: 17179869184,
            prefetch_window: 8,
        }
    }
}

/// A parsed key (section + name + value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key<'a> {
    pub section: &'a str,
    pub name: &'a str,
    pub value: &'a str,
}

/// Parse one `key = value` line (comments and blank lines are skipped).
pub fn parse_line<'a>(line: &'a str) -> Option<Key<'a>> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    if line.starts_with('[') {
        return None; // section headers are tracked by the caller
    }
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    let value = value.trim().trim_matches('"');
    let (section, name) = match key.split_once('.') {
        Some((s, n)) => (s, n),
        None => ("general", key),
    };
    Some(Key { section, name, value })
}

/// Apply the parsed keys onto a config (the recognized subset). Section
/// headers track the current section for unqualified keys.
pub fn apply(config: &mut Config, text: &str) -> usize {
    let mut applied = 0;
    let mut section = "general";
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim();
            continue;
        }
        let Some(k) = parse_line(line) else { continue };
        let resolved = if k.name.contains('.') {
            let (s, n) = k.name.split_once('.').unwrap();
            (s, n, k.value)
        } else if k.section == "general" {
            (section, k.name, k.value)
        } else {
            (k.section, k.name, k.value)
        };
        let (sec, name, value) = resolved;
        match (sec, name) {
            ("general", "control_socket") => {
                // the model-level scope: the daemon's control socket lives at
                // the fixed /tmp path; other values are forward-ignored.
                if value == "/tmp/virthub_control.sock" {
                    config.control_socket = "/tmp/virthub_control.sock";
                    applied += 1;
                }
            }
            ("klnk", "staging_num_pages") => {
                if let Ok(v) = value.parse() {
                    config.staging_num_pages = v;
                    applied += 1;
                }
            }
            ("klnk", "huge_page_size") => {
                if let Ok(v) = value.parse() {
                    config.huge_page_size = v;
                    applied += 1;
                }
            }
            ("transport.tcp", "io_uring_enabled") => {
                config.io_uring_enabled = value == "true";
                applied += 1;
            }
            ("tuning", "memlock_limit") => {
                if let Ok(v) = value.parse() {
                    config.memlock_limit = v;
                    applied += 1;
                }
            }
            ("master.scheduler", "prefetch_window") => {
                if let Ok(v) = value.parse() {
                    config.prefetch_window = v;
                    applied += 1;
                }
            }
            _ => {}
        }
    }
    applied
}

#[cfg(test)]
mod tests {
    /// The probe selects the variant matching the
    /// capability flags.
    #[test]
    fn vector_probe_selects_the_variant() {
        let caps = detect_vector_width(true, true);
        assert_eq!(select_kernel(&caps), "vnni", "the VNNI capability picks the vnni variant");
        let baseline = detect_vector_width(false, true);
        assert_eq!(select_kernel(&baseline), "baseline", "the AVX-512 without VNNI keeps the baseline");
        let plain = detect_vector_width(false, false);
        assert_eq!(select_kernel(&plain), "baseline", "no capabilities: the baseline");
    }

    use super::*;

    /// The reference config's keys apply over the defaults.
    #[test]
    fn the_reference_keys_apply() {
        let mut cfg = Config::defaults();
        let text = "\
[general]
control_socket = \"/tmp/virthub_control.sock\"
[klnk]
staging_num_pages = 32
huge_page_size = 2097152
[transport.tcp]
io_uring_enabled = false
[tuning]
memlock_limit = 17179869184
[master.scheduler]
prefetch_window = 16
";
        assert_eq!(apply(&mut cfg, text), 6);
        assert_eq!(cfg.staging_num_pages, 32);
        assert!(!cfg.io_uring_enabled);
        assert_eq!(cfg.prefetch_window, 16);
    }

    /// Unknown keys are ignored (the forward-compatible rule).
    #[test]
    fn unknown_keys_are_ignored() {
        let mut cfg = Config::defaults();
        let before = cfg.clone();
        let n = apply(&mut cfg, "format_generation = 1\n# a comment\n");
        assert_eq!(n, 0);
        assert_eq!(cfg, before, "nothing changed");
    }
}


