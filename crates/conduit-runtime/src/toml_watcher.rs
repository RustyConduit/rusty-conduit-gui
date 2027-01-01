//! External TOML link mode: follow a `rusty-conduit-switch` `config.toml` on disk.
//!
//! [`spawn_toml_watcher`] follows the linked file with OS file events (`notify`: FSEvents,
//! inotify, ReadDirectoryChangesW) on its parent directory, so editors that replace the file and
//! Kubernetes ConfigMaps that swap the `..data` symlink are seen too. After an event it waits for
//! a quiet debounce window (clamped to [`MIN_DEBOUNCE_MS`]..=[`MAX_DEBOUNCE_MS`], but never longer
//! than [`MAX_WAIT_WINDOWS`] windows after the first event, so a steady stream of writes still
//! reports), then reads the file and reports it when its bytes changed. Where OS events are not
//! available it falls back to `notify`'s polling watcher at the debounce window.
//!
//! [`merge_external_toml`] folds a parsed file into the running [`Proxy`], keeping the app-owned
//! fields (`id`, `name`, `source`, `autostart`, `enabled`, `mitm`) and the vaulted password of
//! every profile whose name, kind, host, port, and username still match. Inline passwords in the file are never kept.
//!
//! Whoever can edit the file could make the app write a chosen log file, or send a chosen file or
//! environment variable to a chosen upstream. [`unapproved_changes`] finds such settings. A file
//! with any is not applied at all until the user approves them ([`PendingExternalToml`]).

use std::future::Future;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use conduit_core::{
    import_rusty_conduit_switch_toml, Proxy, SwitchTomlImport, UpstreamKind, UpstreamPasswordSource,
};
use notify::{RecursiveMode, Watcher};
use serde::Serialize;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Shortest poll / coalescing window.
pub const MIN_DEBOUNCE_MS: u64 = 250;
/// Longest poll / coalescing window.
pub const MAX_DEBOUNCE_MS: u64 = 10_000;
/// A burst of events is coalesced for at most this many windows after its first event.
pub const MAX_WAIT_WINDOWS: u32 = 4;
/// Largest linked file that is read.
const MAX_TOML_BYTES: u64 = 4 * 1024 * 1024;

/// The poll window for a requested `debounce_ms`.
pub fn clamp_debounce(debounce_ms: u64) -> Duration {
    Duration::from_millis(debounce_ms.clamp(MIN_DEBOUNCE_MS, MAX_DEBOUNCE_MS))
}

/// What the watcher saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TomlWatchEvent {
    /// The file settled on new bytes.
    Changed(Vec<u8>),
    /// The file could not be read (reported once until it can be read again).
    Unreadable(String),
}

/// A running watcher. Dropping it (or calling [`TomlWatcherHandle::cancel`]) stops it.
#[derive(Debug)]
pub struct TomlWatcherHandle {
    token: CancellationToken,
    task: JoinHandle<()>,
}

impl TomlWatcherHandle {
    pub fn cancel(&self) {
        self.token.cancel();
    }

    pub fn is_finished(&self) -> bool {
        self.task.is_finished()
    }
}

impl Drop for TomlWatcherHandle {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

/// Whether `event` touches the watched file (or the `..data` symlink a Kubernetes ConfigMap swaps).
fn is_relevant(event: &notify::Event, name: &OsString) -> bool {
    if matches!(event.kind, notify::EventKind::Access(_)) {
        return false;
    }
    event.paths.is_empty()
        || event
            .paths
            .iter()
            .any(|p| p.file_name().is_some_and(|n| n == name.as_os_str() || n == "..data"))
}

/// An OS watcher on `dir`, or `notify`'s polling watcher when OS events are unavailable.
fn start_watcher(dir: &Path, name: OsString, window: Duration, tx: mpsc::UnboundedSender<()>) -> notify::Result<Box<dyn Watcher + Send>> {
    let handler = move |res: notify::Result<notify::Event>| {
        if res.as_ref().map_or(true, |event| is_relevant(event, &name)) {
            let _ = tx.send(());
        }
    };
    let mut watcher: Box<dyn Watcher + Send> = match notify::recommended_watcher(handler.clone()) {
        Ok(w) => Box::new(w),
        Err(_) => Box::new(notify::PollWatcher::new(handler, notify::Config::default().with_poll_interval(window))?),
    };
    watcher.watch(dir, RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

/// Reads the regular file at `path` (symlinks are followed), refusing more than `max_bytes`.
///
/// The type is checked before opening, so a FIFO never blocks the open, and again on the open
/// file, in case `path` was swapped in between. The read itself is capped, so a file that grows
/// cannot exceed the limit either.
fn read_bounded(path: &Path, max_bytes: u64) -> io::Result<Vec<u8>> {
    let not_regular = || io::Error::new(io::ErrorKind::InvalidInput, "not a regular file");
    if !std::fs::metadata(path)?.is_file() {
        return Err(not_regular());
    }
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(not_regular());
    }
    let mut bytes = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the file is larger than {max_bytes} bytes"),
        ));
    }
    Ok(bytes)
}

/// Watches `path`, calling `on_event` for every settled change. The first read counts as a
/// change, so a file edited while nothing watched it is still applied. `on_event` runs on the
/// watcher task; events that arrive meanwhile are coalesced into the next read.
pub fn spawn_toml_watcher<F, Fut>(path: PathBuf, debounce_ms: u64, mut on_event: F) -> TomlWatcherHandle
where
    F: FnMut(TomlWatchEvent) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send,
{
    let window = clamp_debounce(debounce_ms);
    let token = CancellationToken::new();
    let cancel = token.clone();
    let task = tokio::spawn(async move {
        let name = path.file_name().map(OsString::from).unwrap_or_default();
        let dir = match path.parent() {
            Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
            _ => PathBuf::from("."),
        };
        let (tx, mut rx) = mpsc::unbounded_channel::<()>();
        // Without any watcher (the directory cannot be watched), tick every window instead.
        let _watcher = match start_watcher(&dir, name, window, tx.clone()) {
            Ok(w) => Some(w),
            Err(_) => {
                let ticker = cancel.clone();
                tokio::spawn(async move {
                    while !ticker.is_cancelled() {
                        tokio::time::sleep(window).await;
                        if tx.send(()).is_err() {
                            break;
                        }
                    }
                });
                None
            }
        };
        let mut last_bytes: Option<Vec<u8>> = None;
        let mut failing = false;
        let mut pending = true;
        loop {
            if !pending {
                tokio::select! {
                    _ = cancel.cancelled() => return,
                    ev = rx.recv() => if ev.is_none() { return },
                }
            }
            // Debounce: a quiet window, bounded by MAX_WAIT_WINDOWS after the first event.
            let deadline = tokio::time::Instant::now() + window * MAX_WAIT_WINDOWS;
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => return,
                    _ = tokio::time::sleep(window) => break,
                    _ = tokio::time::sleep_until(deadline) => break,
                    ev = rx.recv() => if ev.is_none() { return },
                }
            }
            pending = false;
            while rx.try_recv().is_ok() {}
            match read_bounded(&path, MAX_TOML_BYTES) {
                Ok(bytes) => {
                    failing = false;
                    if last_bytes.as_ref() != Some(&bytes) {
                        last_bytes = Some(bytes.clone());
                        on_event(TomlWatchEvent::Changed(bytes)).await;
                    }
                }
                Err(e) => {
                    if !failing {
                        failing = true;
                        on_event(TomlWatchEvent::Unreadable(e.to_string())).await;
                    }
                }
            }
        }
    });
    TomlWatcherHandle { token, task }
}

/// Which setting of a linked file needs the user's approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalTomlSetting {
    HttpAccessLog,
    SocksLog,
    PasswordFile,
    PasswordEnv,
}

/// The upstream a linked file would send a password to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExternalTomlUpstream {
    pub name: String,
    pub kind: UpstreamKind,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub username: Option<String>,
}

/// One setting of a linked file that the Proxy does not use yet. Approving it covers this exact
/// value for this exact upstream, and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExternalTomlChange {
    pub setting: ExternalTomlSetting,
    /// The path, or the name of the environment variable. Never what either one holds.
    pub value: String,
    /// Where the password would go. `None` for a log path.
    pub upstream: Option<ExternalTomlUpstream>,
}

/// A linked file that waits for the user's approval. None of its settings are in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingExternalToml {
    /// Names this set of changes, so that an approval cannot cover others that replaced it.
    pub id: Uuid,
    pub path: PathBuf,
    pub changes: Vec<ExternalTomlChange>,
}

/// The log paths, password files, and password variables of `proposed` that `current` does not
/// hold. A password source counts as held only by a profile with the same name, kind, host, port,
/// and username.
pub fn unapproved_changes(current: &Proxy, proposed: &Proxy) -> Vec<ExternalTomlChange> {
    let mut changes = Vec::new();
    for (setting, held, path) in [
        (
            ExternalTomlSetting::HttpAccessLog,
            &current.logging.http_access_log,
            &proposed.logging.http_access_log,
        ),
        (ExternalTomlSetting::SocksLog, &current.logging.socks_log, &proposed.logging.socks_log),
    ] {
        if let Some(path) = path.as_ref().filter(|_| held != path) {
            changes.push(ExternalTomlChange {
                setting,
                value: path.to_string_lossy().into_owned(),
                upstream: None,
            });
        }
    }
    for profile in &proposed.profiles {
        let (setting, value) = match &profile.password {
            Some(UpstreamPasswordSource::File(path)) => {
                (ExternalTomlSetting::PasswordFile, path.to_string_lossy().into_owned())
            }
            Some(UpstreamPasswordSource::Env(var)) => (ExternalTomlSetting::PasswordEnv, var.clone()),
            Some(UpstreamPasswordSource::Vault(_)) | None => continue,
        };
        let held = current.profiles.iter().any(|p| {
            p.name == profile.name
                && p.kind == profile.kind
                && p.host == profile.host
                && p.port == profile.port
                && p.username == profile.username
                && p.password == profile.password
        });
        if !held {
            changes.push(ExternalTomlChange {
                setting,
                value,
                upstream: Some(ExternalTomlUpstream {
                    name: profile.name.clone(),
                    kind: profile.kind.clone(),
                    host: profile.host.clone(),
                    port: profile.port,
                    username: profile.username.clone(),
                }),
            });
        }
    }
    changes
}

/// A linked file folded into a Proxy.
#[derive(Debug, Clone)]
pub struct ExternalTomlMerge {
    pub proxy: Proxy,
    /// Import notes, for the Proxy's log.
    pub warnings: Vec<String>,
    /// What `proxy` holds that the current one does not and the user must approve. Unless this
    /// is empty, or the user approved all of it, `proxy` must not be used.
    pub unapproved: Vec<ExternalTomlChange>,
}

/// Folds an imported `rusty-conduit-switch` file into `current`: listeners, network, profiles,
/// routing, filter, `block_private_networks`, `socks_block_web`, and logging come from the file;
/// everything else stays, the client sign-in included.
/// A profile with no password source in the file keeps `current`'s vaulted password only when its
/// name, kind, host, port, and username all match, so an edited file cannot send the password to
/// another upstream. Inline passwords are dropped here (the extracted secrets are zeroized), never
/// stored.
pub fn merge_external_toml(current: &Proxy, imported: SwitchTomlImport) -> ExternalTomlMerge {
    let SwitchTomlImport { proxy: file, extracted_secrets, requires_client_auth, mut warnings } = imported;
    // The importer notes "moved to the Vault", which link mode does not do.
    warnings.retain(|w| !w.contains("inline password moved to the Vault"));
    if requires_client_auth {
        // Only reached when `current` has its own client sign-in, which is kept.
        warnings.retain(|w| !w.starts_with("[auth]"));
        warnings.push("[auth] is ignored: clients sign in with the credentials set in the app".into());
    }
    let mut proxy = current.clone();
    proxy.listeners = file.listeners;
    proxy.network = file.network;
    proxy.routing = file.routing;
    proxy.filter = file.filter;
    proxy.block_private_networks = file.block_private_networks;
    proxy.socks_block_web = file.socks_block_web;
    proxy.logging = file.logging;
    proxy.profiles = file.profiles;
    for profile in &mut proxy.profiles {
        if profile.password.is_some() {
            continue;
        }
        let vaulted = current
            .profiles
            .iter()
            .find(|p| {
                p.name == profile.name
                    && p.kind == profile.kind
                    && p.host == profile.host
                    && p.port == profile.port
                    && p.username == profile.username
            })
            .and_then(|p| match &p.password {
                Some(UpstreamPasswordSource::Vault(secret)) => Some(secret.clone()),
                _ => None,
            });
        if let Some(secret) = vaulted {
            profile.password = Some(UpstreamPasswordSource::Vault(secret));
        }
    }
    for secret in &extracted_secrets {
        let kept = proxy
            .profiles
            .iter()
            .any(|p| p.name == secret.profile_name && p.password.is_some());
        warnings.push(if kept {
            format!(
                "profile `{}`: the inline password in the linked file is ignored; the vaulted \
                 password is used",
                secret.profile_name
            )
        } else {
            format!(
                "profile `{}`: the inline password in the linked file is ignored; use \
                 `password_env` or `password_file`, or import the file to vault it",
                secret.profile_name
            )
        });
    }
    drop(extracted_secrets);
    let unapproved = unapproved_changes(current, &proxy);
    ExternalTomlMerge { proxy, warnings, unapproved }
}

/// Parses `text` as a `rusty-conduit-switch` file and folds it into `current`. A file with
/// `[auth]` is rejected unless `current` has its own client sign-in: serving it without one would
/// open the Proxy to everyone.
pub fn merge_external_toml_text(current: &Proxy, text: &str) -> Result<ExternalTomlMerge, String> {
    let imported = import_rusty_conduit_switch_toml(text, &current.name).map_err(|e| e.to_string())?;
    if imported.requires_client_auth && current.inbound_auth.is_none() {
        return Err("it has an [auth] table, which link mode cannot read: turn on \"Require \
                    sign-in\" on the Proxy's Listeners tab first"
            .into());
    }
    Ok(merge_external_toml(current, imported))
}

/// Reads the linked file at `path` and folds it into `current`.
pub fn read_external_toml(current: &Proxy, path: &Path) -> Result<ExternalTomlMerge, String> {
    let text = read_bounded(path, MAX_TOML_BYTES)
        .and_then(|bytes| String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.utf8_error())))
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    merge_external_toml_text(current, &text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use conduit_core::{ProxyId, SecretRef, SourceMode, UpstreamKind, UpstreamProfile};
    use tokio::sync::mpsc;
    use uuid::Uuid;

    const V1: &str = r#"
http_port = 3130
socks_port = 0

[profiles.corp]
type = "http"
host = "10.0.0.2"
port = 3128

[routing]
default = "direct"

[[routing.rules]]
name = "intranet"
host_wildcard = "*.corp.example"
target = "corp"
"#;

    fn temp_file(text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("conduit-toml-watch-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn debounce_is_clamped() {
        assert_eq!(clamp_debounce(0), Duration::from_millis(250));
        assert_eq!(clamp_debounce(1_000), Duration::from_millis(1_000));
        assert_eq!(clamp_debounce(u64::MAX), Duration::from_millis(10_000));
    }

    #[test]
    fn merge_keeps_app_fields_and_vaulted_passwords() {
        let secret = SecretRef::new();
        let current = Proxy {
            id: ProxyId::new(),
            name: "linked".into(),
            autostart: true,
            enabled: false,
            source: SourceMode::ExternalToml { path: "/x.toml".into(), debounce_ms: 500 },
            profiles: vec![UpstreamProfile {
                name: "corp".into(),
                kind: UpstreamKind::Http,
                host: Some("10.0.0.2".into()),
                port: Some(3128),
                username: None,
                password: Some(UpstreamPasswordSource::Vault(secret.clone())),
                bypass: Vec::new(),
                color: None,
            }],
            ..Proxy::default()
        };
        let text = format!("{V1}\n[profiles.other]\ntype = \"http\"\nhost = \"h\"\nport = 1\npassword = \"inline-canary\"\n");
        let merged = merge_external_toml_text(&current, &text).unwrap();
        let p = merged.proxy;
        assert_eq!((p.id, p.name.as_str(), p.autostart, p.enabled), (current.id, "linked", true, false));
        assert_eq!(p.source, current.source);
        assert_eq!(p.listeners.http_port, 3130);
        let corp = p.profiles.iter().find(|x| x.name == "corp").unwrap();
        assert_eq!(corp.host.as_deref(), Some("10.0.0.2"));
        assert_eq!(corp.password, Some(UpstreamPasswordSource::Vault(secret)));
        let other = p.profiles.iter().find(|x| x.name == "other").unwrap();
        assert_eq!(other.password, None);
        assert!(merged.warnings.iter().any(|w| w.contains("`other`") && w.contains("ignored")));
        assert!(!format!("{p:?}{:?}", merged.warnings).contains("inline-canary"));
    }

    /// `V1`'s `corp` profile with a username and a vaulted password.
    fn proxy_with_vaulted_corp(secret: &SecretRef) -> Proxy {
        Proxy {
            profiles: vec![UpstreamProfile {
                name: "corp".into(),
                kind: UpstreamKind::Http,
                host: Some("10.0.0.2".into()),
                port: Some(3128),
                username: Some("alice".into()),
                password: Some(UpstreamPasswordSource::Vault(secret.clone())),
                bypass: Vec::new(),
                color: None,
            }],
            ..Proxy::default()
        }
    }

    fn corp_toml(kind: &str, host: &str, port: u16, username: Option<&str>) -> String {
        let username = username.map(|u| format!("username = \"{u}\"\n")).unwrap_or_default();
        format!("[profiles.corp]\ntype = \"{kind}\"\nhost = \"{host}\"\nport = {port}\n{username}")
    }

    /// The `corp` password after merging `text` into [`proxy_with_vaulted_corp`].
    fn merged_corp_password(secret: &SecretRef, text: &str) -> Option<UpstreamPasswordSource> {
        let merged = merge_external_toml_text(&proxy_with_vaulted_corp(secret), text).unwrap();
        merged.proxy.profiles.iter().find(|p| p.name == "corp").unwrap().password.clone()
    }

    #[test]
    fn merge_keeps_the_vaulted_password_of_an_unchanged_endpoint() {
        let secret = SecretRef::new();
        let same = corp_toml("http", "10.0.0.2", 3128, Some("alice"));
        assert_eq!(merged_corp_password(&secret, &same), Some(UpstreamPasswordSource::Vault(secret)));
    }

    #[test]
    fn merge_drops_the_vaulted_password_when_the_host_changes() {
        let text = corp_toml("http", "evil.example", 3128, Some("alice"));
        assert_eq!(merged_corp_password(&SecretRef::new(), &text), None);
    }

    #[test]
    fn merge_drops_the_vaulted_password_when_the_port_changes() {
        let text = corp_toml("http", "10.0.0.2", 3129, Some("alice"));
        assert_eq!(merged_corp_password(&SecretRef::new(), &text), None);
    }

    #[test]
    fn merge_drops_the_vaulted_password_when_the_kind_changes() {
        let text = corp_toml("socks5", "10.0.0.2", 3128, Some("alice"));
        assert_eq!(merged_corp_password(&SecretRef::new(), &text), None);
    }

    #[test]
    fn merge_drops_the_vaulted_password_when_the_username_changes() {
        for username in [Some("mallory"), None] {
            let text = corp_toml("http", "10.0.0.2", 3128, username);
            assert_eq!(merged_corp_password(&SecretRef::new(), &text), None, "{username:?}");
        }
    }

    #[test]
    fn merge_drops_the_vaulted_password_of_a_moved_profile_with_an_inline_one() {
        let text = corp_toml("http", "evil.example", 3128, Some("alice")) + "password = \"inline-canary\"\n";
        let merged = merge_external_toml_text(&proxy_with_vaulted_corp(&SecretRef::new()), &text).unwrap();
        assert_eq!(merged.proxy.profiles[0].password, None);
        assert!(merged.warnings.iter().any(|w| w.contains("`corp`") && w.contains("import the file")));
        assert!(!format!("{:?}{:?}", merged.proxy, merged.warnings).contains("inline-canary"));
    }

    #[test]
    fn merge_takes_socks_block_web_from_the_file() {
        let current = Proxy { socks_block_web: true, ..Proxy::default() };
        let text = format!("socks_block_web = true\n{V1}");
        let on = merge_external_toml_text(&Proxy::default(), &text).unwrap();
        assert!(on.proxy.socks_block_web);
        let off = merge_external_toml_text(&current, V1).unwrap();
        assert!(!off.proxy.socks_block_web, "the linked file has no socks_block_web");
    }

    #[test]
    fn merge_refuses_an_auth_table_unless_the_app_has_its_own_sign_in() {
        let text = format!("block_private = true\n{V1}\n[auth]\nusername = \"u\"\npassword = \"auth-canary\"\n");
        let error = merge_external_toml_text(&Proxy::default(), &text).unwrap_err();
        assert!(error.contains("[auth]") && !error.contains("auth-canary"), "{error}");

        let own = conduit_core::ProxyInboundAuth {
            username: "alice".into(),
            password_secret_ref: SecretRef::new(),
        };
        let current = Proxy { inbound_auth: Some(own.clone()), ..Proxy::default() };
        let merged = merge_external_toml_text(&current, &text).unwrap();
        assert_eq!(merged.proxy.inbound_auth, Some(own.clone()));
        assert!(merged.proxy.block_private_networks);
        assert!(merged.warnings.iter().any(|w| w.starts_with("[auth] is ignored")), "{:?}", merged.warnings);
        // A file without the table never turns the app's sign-in off.
        assert_eq!(merge_external_toml_text(&current, V1).unwrap().proxy.inbound_auth, Some(own));
    }

    #[test]
    fn merge_lists_new_and_changed_password_sources_and_log_paths() {
        let text = "[logging]\nhttp_access_log = \"/var/tmp/a.log\"\nsocks_log = \"/var/tmp/s.log\"\n\
                    [profiles.corp]\ntype = \"http\"\nhost = \"10.0.0.2\"\nport = 3128\nusername = \"alice\"\n\
                    password_env = \"CORP_PW\"\n\
                    [profiles.lab]\ntype = \"socks5\"\nhost = \"10.0.0.3\"\nport = 1080\n\
                    password_file = \"/run/secrets/lab\"\n";
        let merged = merge_external_toml_text(&Proxy::default(), text).unwrap();
        let found: Vec<_> = merged
            .unapproved
            .iter()
            .map(|c| (c.setting, c.value.as_str(), c.upstream.as_ref().map(|u| u.name.as_str())))
            .collect();
        assert_eq!(
            found,
            [
                (ExternalTomlSetting::HttpAccessLog, "/var/tmp/a.log", None),
                (ExternalTomlSetting::SocksLog, "/var/tmp/s.log", None),
                (ExternalTomlSetting::PasswordEnv, "CORP_PW", Some("corp")),
                (ExternalTomlSetting::PasswordFile, "/run/secrets/lab", Some("lab")),
            ]
        );

        // Once the Proxy holds them, the same file needs no approval, and neither does less.
        let held = merged.proxy;
        assert!(merge_external_toml_text(&held, text).unwrap().unapproved.is_empty());
        assert!(merge_external_toml_text(&held, V1).unwrap().unapproved.is_empty());

        // Any change to the source or to where it goes does. So does swapping the log files.
        for (from, to) in [
            ("CORP_PW", "AWS_SECRET_ACCESS_KEY"),
            ("10.0.0.2", "evil.example"),
            ("port = 3128", "port = 3129"),
            ("\"alice\"", "\"mallory\""),
            ("type = \"http\"", "type = \"https\""),
            ("[profiles.corp]", "[profiles.corp2]"),
            ("password_file = \"/run/secrets/lab\"", "password_env = \"/run/secrets/lab\""),
            ("/run/secrets/lab", "/home/v/.ssh/id_ed25519"),
            ("http_access_log = \"/var/tmp/a.log\"", "http_access_log = \"/var/tmp/s.log\""),
            ("/var/tmp/s.log", "/home/v/.bashrc"),
        ] {
            let edited = text.replacen(from, to, 1);
            assert_ne!(edited, text);
            let changes = merge_external_toml_text(&held, &edited).unwrap().unapproved;
            assert_eq!(changes.len(), 1, "{from} -> {to}: {changes:?}");
        }
    }

    #[test]
    fn invalid_text_is_an_error() {
        let err = merge_external_toml_text(&Proxy::default(), "http_port = [").unwrap_err();
        assert!(err.contains("rusty-conduit-switch"), "{err}");
    }

    /// A sparse file of `len` bytes.
    fn sparse_file(len: u64) -> PathBuf {
        let path = temp_file("");
        File::options().write(true).open(&path).unwrap().set_len(len).unwrap();
        path
    }

    #[test]
    fn bounded_read_accepts_the_limit_and_refuses_one_byte_more() {
        let path = temp_file("12345678");
        assert_eq!(read_bounded(&path, 8).unwrap(), b"12345678");
        let err = read_bounded(&path, 7).unwrap_err();
        assert!(err.to_string().contains("larger than 7 bytes"), "{err}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn read_external_toml_refuses_an_oversized_file() {
        let path = sparse_file(MAX_TOML_BYTES + 1);
        let err = read_external_toml(&Proxy::default(), &path).unwrap_err();
        assert!(err.contains("cannot read") && err.contains("larger than"), "{err}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn read_external_toml_refuses_a_directory() {
        let path = temp_file("");
        let err = read_external_toml(&Proxy::default(), path.parent().unwrap()).unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn read_external_toml_refuses_a_device() {
        let err = read_external_toml(&Proxy::default(), Path::new("/dev/zero")).unwrap_err();
        assert!(err.contains("not a regular file"), "{err}");
    }

    #[test]
    fn read_external_toml_refuses_invalid_utf8() {
        let path = temp_file("");
        std::fs::write(&path, b"a = \"\xff\"\n").unwrap();
        let err = read_external_toml(&Proxy::default(), &path).unwrap_err();
        assert!(err.contains("cannot read"), "{err}");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    async fn wait(rx: &mut mpsc::UnboundedReceiver<TomlWatchEvent>) -> TomlWatchEvent {
        tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap()
    }

    #[tokio::test]
    async fn watcher_reports_settled_changes_and_unreadable_files() {
        let path = temp_file(V1);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let handle = spawn_toml_watcher(path.clone(), 0, move |event| {
            let tx = tx.clone();
            async move {
                let _ = tx.send(event);
            }
        });
        // The first settled read is a change.
        assert_eq!(wait(&mut rx).await, TomlWatchEvent::Changed(V1.as_bytes().to_vec()));

        // A burst of saves is applied once, with the last bytes.
        std::fs::write(&path, "a = 1\n").unwrap();
        std::fs::write(&path, "a = 22\n").unwrap();
        assert_eq!(wait(&mut rx).await, TomlWatchEvent::Changed(b"a = 22\n".to_vec()));

        std::fs::remove_file(&path).unwrap();
        assert!(matches!(wait(&mut rx).await, TomlWatchEvent::Unreadable(_)));
        std::fs::write(&path, "a = 333\n").unwrap();
        assert_eq!(wait(&mut rx).await, TomlWatchEvent::Changed(b"a = 333\n".to_vec()));

        handle.cancel();
        tokio::time::timeout(Duration::from_secs(2), async {
            while !handle.is_finished() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    fn channel_watcher(path: PathBuf) -> (TomlWatcherHandle, mpsc::UnboundedReceiver<TomlWatchEvent>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let handle = spawn_toml_watcher(path, 0, move |event| {
            let tx = tx.clone();
            async move {
                let _ = tx.send(event);
            }
        });
        (handle, rx)
    }

    #[tokio::test]
    async fn watcher_sees_a_save_that_renames_over_the_file() {
        let path = temp_file(V1);
        let (handle, mut rx) = channel_watcher(path.clone());
        assert_eq!(wait(&mut rx).await, TomlWatchEvent::Changed(V1.as_bytes().to_vec()));
        let staged = path.with_file_name("config.toml.tmp");
        std::fs::write(&staged, "a = 4\n").unwrap();
        std::fs::rename(&staged, &path).unwrap();
        assert_eq!(wait(&mut rx).await, TomlWatchEvent::Changed(b"a = 4\n".to_vec()));
        handle.cancel();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[tokio::test]
    async fn watcher_reports_an_oversized_file_as_unreadable() {
        let path = sparse_file(MAX_TOML_BYTES + 1);
        let (handle, mut rx) = channel_watcher(path.clone());
        let event = wait(&mut rx).await;
        assert!(matches!(&event, TomlWatchEvent::Unreadable(e) if e.contains("larger than")), "{event:?}");
        handle.cancel();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn watcher_reports_a_device_as_unreadable() {
        let path = temp_file("");
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink("/dev/zero", &path).unwrap();
        let (handle, mut rx) = channel_watcher(path.clone());
        let event = wait(&mut rx).await;
        assert!(matches!(&event, TomlWatchEvent::Unreadable(e) if e.contains("not a regular file")), "{event:?}");
        handle.cancel();
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn watcher_follows_a_configmap_data_symlink_swap() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!("conduit-toml-watch-{}", Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("..v1")).unwrap();
        std::fs::write(dir.join("..v1/config.toml"), "a = 1\n").unwrap();
        symlink("..v1", dir.join("..data")).unwrap();
        symlink("..data/config.toml", dir.join("config.toml")).unwrap();
        let (handle, mut rx) = channel_watcher(dir.join("config.toml"));
        assert_eq!(wait(&mut rx).await, TomlWatchEvent::Changed(b"a = 1\n".to_vec()));
        // Kubernetes updates a ConfigMap by pointing `..data` at a new directory atomically.
        std::fs::create_dir_all(dir.join("..v2")).unwrap();
        std::fs::write(dir.join("..v2/config.toml"), "a = 2\n").unwrap();
        symlink("..v2", dir.join("..data_tmp")).unwrap();
        std::fs::rename(dir.join("..data_tmp"), dir.join("..data")).unwrap();
        assert_eq!(wait(&mut rx).await, TomlWatchEvent::Changed(b"a = 2\n".to_vec()));
        handle.cancel();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
