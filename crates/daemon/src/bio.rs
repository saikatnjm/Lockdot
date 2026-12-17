//! Fingerprint (fprintd on Linux), Windows Hello, Touch ID.

use std::time::Duration;

/// Name of the biometric method if one is set up, e.g. "Fingerprint".
pub fn available() -> Option<String> {
    imp::available()
}

/// Ask for a biometric check. Ok(true) = matched.
pub fn verify(reason: &str) -> Result<bool, String> {
    imp::verify(reason)
}

#[allow(dead_code)]
const TIMEOUT: Duration = Duration::from_secs(30);

#[cfg(target_os = "linux")]
mod imp {
    use super::TIMEOUT;
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    fn user() -> String {
        std::env::var("USER").unwrap_or_default()
    }

    pub fn available() -> Option<String> {
        let out = Command::new("fprintd-list").arg(user()).stderr(Stdio::null()).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
        // "Fingerprints for user x on Device (press):" followed by " - #0: right-index-finger"
        (out.status.success() && text.contains(" - #")).then(|| "Fingerprint".to_string())
    }

    pub fn verify(_reason: &str) -> Result<bool, String> {
        let mut child = Command::new("fprintd-verify")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Fingerprint reader is not available".to_string())?;
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if start.elapsed() > TIMEOUT => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Fingerprint timed out".into());
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
                Err(e) => return Err(e.to_string()),
            }
        }
        let mut out = String::new();
        if let Some(mut s) = child.stdout.take() {
            let _ = s.read_to_string(&mut out);
        }
        if out.contains("verify-match") {
            Ok(true)
        } else if out.contains("verify-no-match") {
            Ok(false)
        } else {
            Err("Fingerprint not recognised".into())
        }
    }
}

#[cfg(windows)]
mod imp {
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    };
    use windows::core::HSTRING;

    pub fn available() -> Option<String> {
        let a = UserConsentVerifier::CheckAvailabilityAsync().ok()?.join().ok()?;
        (a == UserConsentVerifierAvailability::Available).then(|| "Windows Hello".to_string())
    }

    pub fn verify(reason: &str) -> Result<bool, String> {
        let op = UserConsentVerifier::RequestVerificationAsync(&HSTRING::from(reason)).map_err(|e| e.to_string())?;
        let r = op.join().map_err(|e| e.to_string())?;
        Ok(r == UserConsentVerificationResult::Verified)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::TIMEOUT;
    use block2::RcBlock;
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    use objc2_local_authentication::{LAContext, LAPolicy};

    pub fn available() -> Option<String> {
        let ctx = unsafe { LAContext::new() };
        unsafe { ctx.canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthenticationWithBiometrics) }
            .ok()
            .map(|_| "Touch ID".to_string())
    }

    pub fn verify(reason: &str) -> Result<bool, String> {
        let ctx = unsafe { LAContext::new() };
        let (tx, rx) = std::sync::mpsc::channel::<bool>();
        let block = RcBlock::new(move |ok: Bool, _err: *mut NSError| {
            let _ = tx.send(ok.as_bool());
        });
        unsafe {
            ctx.evaluatePolicy_localizedReason_reply(
                LAPolicy::DeviceOwnerAuthenticationWithBiometrics,
                &NSString::from_str(reason),
                &block,
            )
        };
        rx.recv_timeout(TIMEOUT * 2).map_err(|_| "Touch ID timed out".to_string())
    }
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
mod imp {
    pub fn available() -> Option<String> {
        None
    }
    pub fn verify(_: &str) -> Result<bool, String> {
        Err("not supported".into())
    }
}
