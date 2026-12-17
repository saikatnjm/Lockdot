//! PIN / pattern / password hashing (Argon2id) and recovery codes.

use argon2::password_hash::rand_core::{OsRng, RngCore};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LockType {
    #[default]
    Pin,
    Pattern,
    Password,
}

impl LockType {
    pub fn as_str(self) -> &'static str {
        match self {
            LockType::Pin => "pin",
            LockType::Pattern => "pattern",
            LockType::Password => "password",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "pattern" => LockType::Pattern,
            "password" => LockType::Password,
            _ => LockType::Pin,
        }
    }
}

/// The memory is used only for a moment while checking, then given back.
/// Online guessing is also stopped by the growing wrong-try lockout.
fn hasher() -> Argon2<'static> {
    // OWASP minimum for Argon2id: 19 MiB, 2 passes. Old hashes keep their own
    // parameters (stored in the hash), so they still verify.
    let params = Params::new(19 * 1024, 2, 1, None).expect("valid argon2 params");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

pub fn hash(secret: &str) -> String {
    let salt = SaltString::generate(&mut OsRng);
    hasher()
        .hash_password(secret.as_bytes(), &salt)
        .expect("argon2 hashing")
        .to_string()
}

pub fn verify(secret: &str, phc: &str) -> bool {
    match PasswordHash::new(phc) {
        Ok(h) => hasher().verify_password(secret.as_bytes(), &h).is_ok(),
        Err(_) => false,
    }
}

/// Minimum rules per lock type. Returns a message for the UI.
pub fn validate(kind: LockType, secret: &str) -> Result<(), &'static str> {
    match kind {
        LockType::Pin => {
            if secret.len() < 4 || secret.len() > 12 || !secret.bytes().all(|b| b.is_ascii_digit()) {
                return Err("PIN must be 4 to 12 digits");
            }
        }
        LockType::Pattern => {
            // A pattern is dot numbers 1..9 joined by '-', e.g. "1-5-9-6".
            let dots: Vec<&str> = secret.split('-').filter(|s| !s.is_empty()).collect();
            if dots.len() < 4 {
                return Err("Connect at least 4 dots");
            }
        }
        LockType::Password => {
            if secret.chars().count() < 4 {
                return Err("Password must be at least 4 characters");
            }
        }
    }
    Ok(())
}

/// A recovery code like `K7QF-2M9X-WD4R-8HTC`. Shown once; only its hash is kept.
pub fn new_recovery_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut bytes = [0u8; 16];
    OsRng.fill_bytes(&mut bytes);
    let chars: Vec<char> = bytes
        .iter()
        .map(|b| ALPHABET[(*b as usize) % ALPHABET.len()] as char)
        .collect();
    chars
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// Normalise a typed recovery code (case, spaces, dashes).
pub fn normalize_recovery(code: &str) -> String {
    let clean: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    clean
        .as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_roundtrip() {
        let h = hash("1234");
        assert!(verify("1234", &h));
        assert!(!verify("4321", &h));
    }

    #[test]
    fn recovery_format() {
        let c = new_recovery_code();
        assert_eq!(c.len(), 19);
        assert_eq!(normalize_recovery(&c.to_lowercase().replace('-', " ")), c);
    }

    #[test]
    fn validation() {
        assert!(validate(LockType::Pin, "123").is_err());
        assert!(validate(LockType::Pin, "12a4").is_err());
        assert!(validate(LockType::Pin, "1234").is_ok());
        assert!(validate(LockType::Pattern, "1-2-3").is_err());
        assert!(validate(LockType::Pattern, "1-2-3-6").is_ok());
    }
}
