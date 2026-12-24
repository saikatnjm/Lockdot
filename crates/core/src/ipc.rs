//! Local messages between the engine (`lockdotd`) and the app (`lockdot`).
//! One JSON object per line over a per-user local socket (Unix socket or
//! Windows named pipe). Nothing ever leaves the computer.

use crate::secret::LockType;
use interprocess::local_socket::{prelude::*, ListenerOptions, Stream};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Request {
    Status,
    /// Settings changed on disk: read them again.
    Reload,
    /// Lock every protected app now (closes open sessions).
    /// `quiet`: from Lockdot's own window. Each app then asks when you go back
    /// to it, instead of all of them right now.
    LockAll {
        #[serde(default)]
        quiet: bool,
    },
    /// A lock screen announcing itself for a pending unlock.
    PromptHello { prompt: u64 },
    /// Check a PIN/pattern/password. With `prompt`, a success unlocks that app.
    Verify { prompt: Option<u64>, secret: String },
    /// The user closed the lock screen without unlocking.
    Cancel { prompt: u64 },
    /// Start fingerprint / Windows Hello / Touch ID for a lock screen.
    Biometric { prompt: Option<u64> },
    /// Reset the secret with the recovery code.
    Recover { code: String, lock_type: LockType, new_secret: String },
    /// Pause protection for `minutes` (0 resumes). Needs the secret.
    Pause { secret: String, minutes: u32 },
    /// Switch profile. Needs the secret unless switching to a lock-everything profile.
    SetProfile { name: String, secret: Option<String> },
    /// Stop the engine. Needs the secret.
    Quit { secret: String },
    /// Show the lock screen again for apps frozen while you were away.
    ShowWaiting,
    /// Lockdot was opened: put the tray icon back if it was closed with Quit.
    ShowTray,
    /// From the root helper: a locked program is about to start. Reply
    /// `Verified { ok }` once the user unlocked (allow) or cancelled (deny).
    HelperExec { path: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StatusInfo {
    pub version: String,
    pub setup_done: bool,
    pub protecting: bool,
    pub paused_secs: u64,
    pub active_profile: String,
    pub protected_apps: u32,
    /// Apps frozen and waiting for an unlock.
    pub waiting: Vec<String>,
    /// Apps unlocked right now.
    pub unlocked: Vec<String>,
    pub biometric: Option<String>,
    pub helper_active: bool,
    pub tamper_warning: Option<String>,
    pub lock_type: String,
    pub pin_length: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Response {
    Ok,
    Error { message: String },
    Status(StatusInfo),
    PromptInfo {
        app_name: String,
        app_icon: Option<String>,
        lock_type: LockType,
        pin_length: u32,
        /// Name of the biometric method if available ("Fingerprint", "Windows Hello", "Touch ID").
        biometric: Option<String>,
        attempts_left: u32,
        wait_secs: u32,
        /// Start behind a fake "not responding" box.
        #[serde(default)]
        decoy: bool,
    },
    Verified { ok: bool, attempts_left: u32, wait_secs: u32 },
    /// Pushed to a lock screen: the app was unlocked (e.g. by fingerprint). Close.
    Unlocked,
    /// Pushed to a lock screen: no longer needed (app exited, protection paused). Close.
    Close,
    /// Pushed to a lock screen: biometric attempt failed; message for the user.
    BiometricFailed { message: String },
}

fn name() -> std::io::Result<interprocess::local_socket::Name<'static>> {
    let n = crate::paths::socket_name();
    #[cfg(unix)]
    {
        use interprocess::local_socket::GenericFilePath;
        n.to_fs_name::<GenericFilePath>()
    }
    #[cfg(windows)]
    {
        use interprocess::local_socket::GenericNamespaced;
        n.to_ns_name::<GenericNamespaced>()
    }
}

pub fn listen() -> std::io::Result<interprocess::local_socket::Listener> {
    let l = ListenerOptions::new().name(name()?).try_overwrite(true).create_sync()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(crate::paths::socket_name(), std::fs::Permissions::from_mode(0o600));
    }
    Ok(l)
}

/// A connected line-based JSON channel.
pub struct Conn {
    reader: BufReader<ArcStream>,
    writer: ArcStream,
}

/// A shared handle to one stream; `&Stream` reads and writes.
#[derive(Clone)]
pub struct ArcStream(pub Arc<Stream>);

impl std::io::Read for ArcStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        (&*self.0).read(buf)
    }
}

impl Write for ArcStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        (&*self.0).write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        (&*self.0).flush()
    }
}

impl ArcStream {
    pub fn send<T: Serialize>(&mut self, msg: &T) -> std::io::Result<()> {
        let mut line = serde_json::to_vec(msg).map_err(std::io::Error::other)?;
        line.push(b'\n');
        self.write_all(&line)?;
        self.flush()
    }
}

impl Conn {
    pub fn connect() -> std::io::Result<Conn> {
        Ok(Conn::from_stream(Stream::connect(name()?)?))
    }

    pub fn from_stream(s: Stream) -> Conn {
        let a = ArcStream(Arc::new(s));
        Conn { reader: BufReader::new(a.clone()), writer: a }
    }

    pub fn send<T: Serialize>(&mut self, msg: &T) -> std::io::Result<()> {
        self.writer.send(msg)
    }

    /// Blocking read of the next message. `Ok(None)` when the peer closed.
    pub fn recv<T: for<'de> Deserialize<'de>>(&mut self) -> std::io::Result<Option<T>> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self.reader.read_line(&mut line)?;
            if n == 0 {
                return Ok(None);
            }
            if line.len() > 64 * 1024 {
                return Err(std::io::Error::other("message too large"));
            }
            if line.trim().is_empty() {
                continue;
            }
            return serde_json::from_str(&line).map(Some).map_err(std::io::Error::other);
        }
    }

    pub fn set_timeout(&self, t: Option<Duration>) {
        let _ = self.writer.0.set_recv_timeout(t);
    }

    /// A handle the engine keeps to push messages to this peer later.
    pub fn sender(&self) -> ArcStream {
        self.writer.clone()
    }

    pub fn into_parts(self) -> (BufReader<ArcStream>, ArcStream) {
        (self.reader, self.writer)
    }
}

/// One request, one reply.
pub fn request(req: &Request) -> std::io::Result<Response> {
    let mut c = Conn::connect()?;
    c.set_timeout(Some(Duration::from_secs(5)));
    c.send(req)?;
    c.recv()?.ok_or_else(|| std::io::Error::other("engine closed the connection"))
}

/// Is the engine running?
pub fn status() -> Option<StatusInfo> {
    match request(&Request::Status) {
        Ok(Response::Status(s)) => Some(s),
        _ => None,
    }
}
