//! Provider credentials in the operating system's key store (Phase F, docs/PHASE_F_DESIGN.md).
//!
//! - The key store is the only place a key is kept: Secret Service on Linux, Credential Manager on
//!   Windows, the login Keychain on macOS. There is no plaintext or encrypted-file fallback (owner
//!   decision 3): without a key store, nothing is saved.
//! - SQLite holds metadata only (times and check results), written after the key store, and is
//!   reconciled against the key store whenever it is listed.
//! - A key lives in a [`Secret`] only for one operation: zeroed when dropped, never printed.

pub mod stage_keys;
pub mod store;
pub mod vault;

use std::fmt;
use zeroize::Zeroizing;

/// One credential value. Its memory is zeroed when dropped (best effort: the allocator may have
/// moved earlier copies), and `Debug` never shows it. There is deliberately no `Display`.
#[derive(Clone)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(value: String) -> Self {
        Secret(Zeroizing::new(value))
    }

    /// The value, for the key store, a child's environment and exact redaction only.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Constant-time comparison (no early exit on the first differing byte).
    pub fn same_as(&self, other: &Secret) -> bool {
        let (a, b) = (self.0.as_bytes(), other.0.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

/// Longest key accepted (provider keys are well under 200 characters; Windows allows 2560 bytes).
pub const MAX_KEY_LEN: usize = 2048;

/// Checks the shape of a pasted key without ever repeating it: printable ASCII, no spaces, like
/// Explainroo's own `connect`. Surrounding whitespace from a paste is removed.
pub fn parse_key(raw: String) -> Result<Secret, String> {
    let raw = Zeroizing::new(raw);
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("No key came in, so nothing was saved.".into());
    }
    if trimmed.len() > MAX_KEY_LEN {
        return Err("That is too long to be an API key. Nothing was saved.".into());
    }
    if !trimmed.bytes().all(|b| (0x21..=0x7e).contains(&b)) {
        return Err(
            "That does not look like a key: it has spaces or unusual characters. Nothing was saved."
                .into(),
        );
    }
    Ok(Secret::new(trimmed.to_string()))
}

/// Environment variable names are the key store's account names (`ELEVENLABS_API_KEY`).
pub fn valid_env_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('A'..='Z'))
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && name.len() <= 64
}

#[cfg(test)]
mod tests;
