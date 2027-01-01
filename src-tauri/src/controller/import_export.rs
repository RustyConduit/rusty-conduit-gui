//! U4 import / export: AirSwitch / ZeroOmega / SwitchyOmega `.bak` import, `config.toml`
//! import and export for the three CLIs, and External TOML link mode.
//!
//! Inline passwords found in an imported file go straight into the Vault (the vault must be
//! unlocked) and the Proxy keeps only a [`SecretRef`]. No preview, result, or export ever
//! carries a plaintext secret: exported vaulted passwords become `password_env` references.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use conduit_core::{
    detect_cli_toml_format, export_cli_toml, import_airswitch_bak, import_cli_toml,
    proxy_referenced_tunnels, validate_proxy_with_tunnels, CliTomlFormat, CliTomlImport, ExtractedSecret, Proxy,
    ProxyId, RoutingTablesConfig, SecretRef, SourceMode, Tunnel, UpstreamKind, UpstreamPasswordSource,
    UpstreamProfile,
};
use conduit_runtime::toml_watcher::ExternalTomlChange;
use conduit_runtime::{clamp_debounce, read_external_toml, ProxySnapshot};
use conduit_vault::VaultError;
use serde::Serialize;
use uuid::Uuid;

use super::keys::write_private_file;
use super::proxies::ProxySaveResult;
use super::{secret_ref_from_record, AppController, AppError};

/// Largest CLI `config.toml` or AirSwitch `.bak` that is read.
const MAX_TEXT_BYTES: u64 = 16 * 1024 * 1024;

/// One imported upstream profile, as the import preview lists it. No secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedProfileSummary {
    pub name: String,
    /// `http`, `https`, `socks5`, `socks4a`, `composite`, or `tunnel`.
    pub kind: &'static str,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub username: Option<String>,
    /// An inline password was found and will be stored in the Vault on commit.
    pub password_extracted: bool,
    /// `vault`, `env`, or `file` when the profile already names a password source.
    pub password_source: Option<&'static str>,
}

/// What an AirSwitch `.bak` would import. Never carries passwords.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AirSwitchPreview {
    pub suggested_name: String,
    pub profile_count: usize,
    pub rule_count: usize,
    pub extracted_password_count: usize,
    pub warnings: Vec<String>,
    pub profiles: Vec<ImportedProfileSummary>,
}

/// What committing an AirSwitch import saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AirSwitchCommitResult {
    pub proxy: Proxy,
    pub warnings: Vec<String>,
    /// Passwords stored in the Vault.
    pub stored_passwords: usize,
}

/// What a `config.toml` would import. Never carries passwords.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TomlImportPreview {
    pub format: CliTomlFormat,
    /// `format` was detected from the file, not given.
    pub detected: bool,
    pub proxy_name: Option<String>,
    /// The Tunnel a `rusty-conduit-ssh` file creates.
    pub tunnel_name: Option<String>,
    pub profile_count: usize,
    pub rule_count: usize,
    pub extracted_password_count: usize,
    pub warnings: Vec<String>,
    /// What must be completed by hand after import.
    pub notes: Vec<String>,
    pub profiles: Vec<ImportedProfileSummary>,
}

/// What committing a `config.toml` import saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TomlImportCommitResult {
    pub format: CliTomlFormat,
    pub proxy: Option<Proxy>,
    pub tunnel: Option<Tunnel>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    /// Passwords stored in the Vault.
    pub stored_passwords: usize,
}

/// An exported `config.toml`. `toml` never contains a plaintext secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TomlExportResult {
    pub format: CliTomlFormat,
    pub toml: String,
    pub notes: Vec<String>,
    /// Where it was written (owner-only), when a path was given.
    pub path: Option<PathBuf>,
}

fn kind_label(kind: &UpstreamKind) -> &'static str {
    match kind {
        UpstreamKind::Http => "http",
        UpstreamKind::Https { .. } => "https",
        UpstreamKind::Socks5 => "socks5",
        UpstreamKind::Socks4a => "socks4a",
        UpstreamKind::Composite { .. } => "composite",
        UpstreamKind::Tunnel { .. } => "tunnel",
    }
}

fn summarize(profiles: &[UpstreamProfile], secrets: &[ExtractedSecret]) -> Vec<ImportedProfileSummary> {
    profiles
        .iter()
        .map(|p| ImportedProfileSummary {
            name: p.name.clone(),
            kind: kind_label(&p.kind),
            host: p.host.clone(),
            port: p.port,
            username: p.username.clone(),
            password_extracted: secrets.iter().any(|s| s.profile_name == p.name),
            password_source: p.password.as_ref().map(|s| match s {
                UpstreamPasswordSource::Vault(_) => "vault",
                UpstreamPasswordSource::Env(_) => "env",
                UpstreamPasswordSource::File(_) => "file",
            }),
        })
        .collect()
}

/// Rules across the unified table and the split overrides.
pub(crate) fn rule_count(routing: &RoutingTablesConfig) -> usize {
    routing.rules.len()
        + routing.http.as_ref().map_or(0, |t| t.rules.len())
        + routing.socks.as_ref().map_or(0, |t| t.rules.len())
}

/// Reads the regular file at `path` (symlinks are followed), refusing more than `max_bytes`.
/// `label` names what the file should be: "this file is too large to be a {label}".
///
/// The type is checked before opening, so a FIFO never blocks the open, and again on the open
/// file, in case `path` was swapped in between. The read itself is capped, so a file that grows
/// cannot exceed the limit either.
pub(super) fn read_bounded_file(path: &Path, max_bytes: u64, label: &str) -> Result<Vec<u8>, AppError> {
    let io_error = |e: std::io::Error| AppError::Io(format!("cannot read {}: {e}", path.display()));
    let not_regular = || AppError::Io(format!("cannot read {}: not a regular file", path.display()));
    if !fs::metadata(path).map_err(io_error)?.is_file() {
        return Err(not_regular());
    }
    let file = File::open(path).map_err(io_error)?;
    if !file.metadata().map_err(io_error)?.is_file() {
        return Err(not_regular());
    }
    let mut bytes = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut bytes).map_err(io_error)?;
    if bytes.len() as u64 > max_bytes {
        return Err(AppError::Invalid(format!("this file is too large to be a {label}")));
    }
    Ok(bytes)
}

/// [`read_bounded_file`] for a UTF-8 text file.
pub(super) fn read_bounded_text(path: &Path, max_bytes: u64, label: &str) -> Result<String, AppError> {
    String::from_utf8(read_bounded_file(path, max_bytes, label)?)
        .map_err(|e| AppError::Io(format!("cannot read {}: {}", path.display(), e.utf8_error())))
}

fn read_text(path: &Path) -> Result<String, AppError> {
    read_bounded_text(path, MAX_TEXT_BYTES, "config file")
}

fn invalid(error: impl ToString) -> AppError {
    AppError::Invalid(error.to_string())
}

fn changes_replaced() -> AppError {
    AppError::Invalid("the linked file no longer asks for these changes: check what it asks for now".into())
}

/// The name an imported `config.toml` gets when none is given.
fn default_toml_name(format: CliTomlFormat) -> String {
    format!("{} import", format.cli_name())
}

/// A parsed `config.toml`, normalized across the three CLIs. `warnings` lists the settings that
/// [`import_cli_toml`] refused to take from a file: the preview and the commit both show them.
struct ParsedToml {
    format: CliTomlFormat,
    detected: bool,
    proxy: Option<Proxy>,
    tunnel: Option<Tunnel>,
    secrets: Vec<ExtractedSecret>,
    warnings: Vec<String>,
    notes: Vec<String>,
}

fn parse_toml(path: &Path, format: Option<CliTomlFormat>, name: Option<&str>) -> Result<ParsedToml, AppError> {
    let text = read_text(path)?;
    let detected = format.is_none();
    let format = format.unwrap_or_else(|| detect_cli_toml_format(&text));
    let name = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| default_toml_name(format));
    let parsed = match import_cli_toml(&text, format, &name).map_err(invalid)? {
        CliTomlImport::RustyConduit(out) => ParsedToml {
            format,
            detected,
            proxy: Some(out.proxy),
            tunnel: None,
            secrets: Vec::new(),
            warnings: out.warnings,
            notes: Vec::new(),
        },
        CliTomlImport::RustyConduitSsh(out) => ParsedToml {
            format,
            detected,
            proxy: out.proxy,
            tunnel: Some(out.tunnel),
            secrets: Vec::new(),
            warnings: out.warnings,
            notes: out.notes,
        },
        CliTomlImport::RustyConduitSwitch(out) => ParsedToml {
            format,
            detected,
            proxy: Some(out.proxy),
            tunnel: None,
            secrets: out.extracted_secrets,
            warnings: out.warnings,
            notes: Vec::new(),
        },
    };
    Ok(parsed)
}

impl AppController {
    /// Stores every extracted password in the Vault and points its profile at the record.
    /// Refuses with [`VaultError::Locked`] before storing anything when the vault is locked.
    /// Returns the record ids written, for rollback.
    fn vault_extracted(
        &self,
        proxy: &mut Proxy,
        secrets: Vec<ExtractedSecret>,
    ) -> Result<Vec<String>, AppError> {
        if secrets.is_empty() {
            return Ok(Vec::new());
        }
        let mut vault = self.vault_write();
        if !vault.is_unlocked() {
            return Err(AppError::Vault(VaultError::Locked));
        }
        let mut stored: Vec<String> = Vec::new();
        for secret in secrets {
            let Some(profile) = proxy.profiles.iter_mut().find(|p| p.name == secret.profile_name) else {
                continue;
            };
            let id = match vault.put_upstream_password(secret.password.as_bytes()) {
                Ok(id) => id,
                Err(error) => {
                    for id in &stored {
                        let _ = vault.delete_secret(id);
                    }
                    return Err(error.into());
                }
            };
            let secret_ref: SecretRef = secret_ref_from_record(&id)?;
            profile.password = Some(UpstreamPasswordSource::Vault(secret_ref));
            stored.push(id);
        }
        Ok(stored)
    }

    /// Deletes vault records written by a commit that then failed.
    fn rollback_vaulted(&self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let mut vault = self.vault_write();
        for id in ids {
            let _ = vault.delete_secret(id);
        }
    }

    // -----------------------------------------------------------------------------------------
    // AirSwitch / ZeroOmega / SwitchyOmega `.bak`.
    // -----------------------------------------------------------------------------------------

    pub fn preview_airswitch_import(&self, path: &Path) -> Result<AirSwitchPreview, AppError> {
        let out = import_airswitch_bak(&read_text(path)?, None).map_err(invalid)?;
        Ok(AirSwitchPreview {
            suggested_name: out.proxy.name.clone(),
            profile_count: out.profile_count,
            rule_count: rule_count(&out.proxy.routing),
            extracted_password_count: out.extracted_secrets.len(),
            profiles: summarize(&out.proxy.profiles, &out.extracted_secrets),
            warnings: out.warnings,
        })
    }

    /// Imports a `.bak` as a new Proxy, or replaces the profiles and routing of
    /// `target_proxy_id` (its listeners, MITM, logging, and filter stay). Extracted passwords
    /// are vaulted; a locked vault is refused before anything is saved.
    pub async fn commit_airswitch_import(
        &self,
        path: PathBuf,
        proxy_name: Option<String>,
        target_proxy_id: Option<ProxyId>,
    ) -> Result<AirSwitchCommitResult, AppError> {
        let out = super::run_blocking(move || {
            import_airswitch_bak(&read_text(&path)?, None).map_err(invalid)
        })
        .await?;
        let mut proxy = match target_proxy_id {
            Some(id) => {
                let mut existing = self.proxy_profile(id)?;
                existing.profiles = out.proxy.profiles;
                existing.routing = out.proxy.routing;
                existing
            }
            None => Proxy { id: ProxyId::new(), ..out.proxy },
        };
        if let Some(name) = proxy_name.filter(|n| !n.trim().is_empty()) {
            proxy.name = name;
        }
        let controller = self.clone();
        let secrets = out.extracted_secrets;
        let (proxy, stored) = super::run_blocking(move || {
            let stored = controller.vault_extracted(&mut proxy, secrets)?;
            Ok((proxy, stored))
        })
        .await?;
        let saved = match self.upsert_proxy(proxy).await {
            Ok(saved) => saved,
            Err(error) => {
                self.rollback_vaulted(&stored);
                return Err(error);
            }
        };
        Ok(AirSwitchCommitResult {
            proxy: saved.profile,
            warnings: out.warnings,
            stored_passwords: stored.len(),
        })
    }

    // -----------------------------------------------------------------------------------------
    // CLI `config.toml`.
    // -----------------------------------------------------------------------------------------

    /// What `path` would import. `format` is detected when `None`.
    pub fn preview_toml_import(
        &self,
        path: &Path,
        format: Option<CliTomlFormat>,
    ) -> Result<TomlImportPreview, AppError> {
        let parsed = parse_toml(path, format, None)?;
        let (profiles, rules) = parsed.proxy.as_ref().map_or((Vec::new(), 0), |p| {
            (summarize(&p.profiles, &parsed.secrets), rule_count(&p.routing))
        });
        Ok(TomlImportPreview {
            format: parsed.format,
            detected: parsed.detected,
            proxy_name: parsed.proxy.as_ref().map(|p| p.name.clone()),
            tunnel_name: parsed.tunnel.as_ref().map(|t| t.name.clone()),
            profile_count: profiles.len(),
            rule_count: rules,
            extracted_password_count: parsed.secrets.len(),
            warnings: parsed.warnings,
            notes: parsed.notes,
            profiles,
        })
    }

    /// Imports `path`: vaults extracted passwords, saves the Tunnel (for `rusty-conduit-ssh`)
    /// and then the Proxy, pointed at the saved Tunnel.
    pub async fn commit_toml_import(
        &self,
        path: PathBuf,
        format: Option<CliTomlFormat>,
        name: Option<String>,
    ) -> Result<TomlImportCommitResult, AppError> {
        let parsed = super::run_blocking(move || parse_toml(&path, format, name.as_deref())).await?;
        let ParsedToml { format, proxy, tunnel, secrets, warnings, notes, .. } = parsed;
        let Some(mut proxy) = proxy else {
            let tunnel = match tunnel {
                Some(tunnel) => Some(self.upsert_tunnel(tunnel)?),
                None => None,
            };
            return Ok(TomlImportCommitResult {
                format,
                proxy: None,
                tunnel,
                warnings,
                notes,
                stored_passwords: 0,
            });
        };
        proxy.id = ProxyId::new();

        let controller = self.clone();
        let (mut proxy, stored) = super::run_blocking(move || {
            let stored = controller.vault_extracted(&mut proxy, secrets)?;
            Ok((proxy, stored))
        })
        .await?;

        let saved_tunnel = match tunnel {
            Some(tunnel) => {
                let imported_id = tunnel.id;
                match self.upsert_tunnel(tunnel) {
                    Ok(saved) => {
                        for profile in &mut proxy.profiles {
                            if let UpstreamKind::Tunnel { tunnel_id } = &mut profile.kind {
                                if *tunnel_id == imported_id {
                                    *tunnel_id = saved.id;
                                }
                            }
                        }
                        Some(saved)
                    }
                    Err(error) => {
                        self.rollback_vaulted(&stored);
                        return Err(error);
                    }
                }
            }
            None => None,
        };
        // Save v2 `@tunnel:<id>` targets now rather than a legacy `tunnel` profile that only
        // the next startup would migrate.
        conduit_core::migrate_tunnel_profiles(&mut proxy);

        let saved = match self.upsert_proxy(proxy).await {
            Ok(saved) => saved,
            Err(error) => {
                self.rollback_vaulted(&stored);
                if let Some(tunnel) = &saved_tunnel {
                    let _ = self.delete_tunnel(tunnel.id, true).await;
                }
                return Err(error);
            }
        };
        Ok(TomlImportCommitResult {
            format,
            proxy: Some(saved.profile),
            tunnel: saved_tunnel,
            warnings,
            notes,
            stored_passwords: stored.len(),
        })
    }

    /// Exports a saved Proxy as a `config.toml`, writing it owner-only to `path` when given.
    pub fn export_proxy_toml(
        &self,
        proxy_id: ProxyId,
        format: CliTomlFormat,
        path: Option<PathBuf>,
    ) -> Result<TomlExportResult, AppError> {
        let config = self.config_snapshot();
        let proxy = config
            .proxies
            .iter()
            .find(|p| p.id == proxy_id)
            .ok_or_else(|| AppError::NotFound { kind: "proxy", id: proxy_id.to_string() })?;
        let referenced = proxy_referenced_tunnels(proxy);
        let tunnels: Vec<Tunnel> = config
            .tunnels
            .iter()
            .filter(|t| referenced.contains(&t.id))
            .cloned()
            .collect();
        let export = export_cli_toml(format, proxy, &tunnels).map_err(invalid)?;
        if let Some(path) = &path {
            write_private_file(path, export.toml.as_bytes())?;
        }
        Ok(TomlExportResult { format, toml: export.toml, notes: export.notes, path })
    }

    // -----------------------------------------------------------------------------------------
    // External TOML link mode.
    // -----------------------------------------------------------------------------------------

    /// Links a Proxy to a `rusty-conduit-switch` file: it must parse now; its settings are
    /// applied and the running Proxy then follows the file. A file that needs approval is linked
    /// without applying anything, and its changes wait in the snapshot.
    pub async fn link_proxy_external_toml(
        &self,
        proxy_id: ProxyId,
        path: PathBuf,
        debounce_ms: u64,
    ) -> Result<ProxySaveResult, AppError> {
        let mut current = self.proxy_profile(proxy_id)?;
        let debounce_ms = u64::try_from(clamp_debounce(debounce_ms).as_millis()).unwrap_or(u64::MAX);
        current.source = SourceMode::ExternalToml { path: path.clone(), debounce_ms };
        self.follow_external_toml(current, path, &[]).await
    }

    /// Saves `current` with the settings of the file at `path`, which it is linked to. When the
    /// file has a log path, password file, or password variable that is neither in `current` nor
    /// in `approved`, none of its settings are used: only the link is saved, and the changes wait in the snapshot's `pending_external_toml`.
    async fn follow_external_toml(
        &self,
        current: Proxy,
        path: PathBuf,
        approved: &[ExternalTomlChange],
    ) -> Result<ProxySaveResult, AppError> {
        let id = current.id;
        // Read before the file, so a change held meanwhile is not cleared below.
        let pending = self.proxies().pending_external_toml(id)?;
        let read_path = path.clone();
        let (current, merged) = super::run_blocking(move || {
            let merged = read_external_toml(&current, &read_path).map_err(AppError::Invalid)?;
            Ok((current, merged))
        })
        .await?;
        if merged.unapproved.iter().all(|change| approved.contains(change)) {
            let mut saved = self.upsert_proxy(merged.proxy).await?;
            if let Some(pending) = pending {
                self.proxies().clear_pending_external_toml(id, pending.id)?;
                saved.snapshot = self.proxies().snapshot(id)?;
            }
            return Ok(saved);
        }
        // Nobody should be asked to approve a file that could not be used anyway.
        validate_proxy_with_tunnels(&merged.proxy, &self.config_snapshot().tunnels, &[])?;
        // Only a new link needs saving. Saving again would take a running Proxy back behind the
        // edits it already follows, which are not stored in `config.json`.
        let (profile, reloaded, reload_error) = if self.proxy_profile(id)? == current {
            (current, false, None)
        } else {
            let saved = self.upsert_proxy(current).await?;
            (saved.profile, saved.reloaded, saved.reload_error)
        };
        self.proxies().hold_external_toml(id, &path, merged.unapproved)?;
        Ok(ProxySaveResult { profile, snapshot: self.proxies().snapshot(id)?, reloaded, reload_error })
    }

    /// Applies the linked file after the user approved the pending changes named `pending_id`. The
    /// file is read again: if it now asks for anything else, it waits for approval once more.
    pub async fn approve_external_toml_changes(
        &self,
        proxy_id: ProxyId,
        pending_id: Uuid,
    ) -> Result<ProxySaveResult, AppError> {
        let current = self.proxy_profile(proxy_id)?;
        let pending = self
            .proxies()
            .pending_external_toml(proxy_id)?
            .filter(|p| p.id == pending_id)
            .ok_or_else(changes_replaced)?;
        if !matches!(&current.source, SourceMode::ExternalToml { path, .. } if *path == pending.path) {
            return Err(changes_replaced());
        }
        self.follow_external_toml(current, pending.path, &pending.changes).await
    }

    /// Drops the pending changes named `pending_id`. The Proxy keeps its settings, and asks again
    /// when the file changes or is read anew.
    pub fn dismiss_external_toml_changes(
        &self,
        proxy_id: ProxyId,
        pending_id: Uuid,
    ) -> Result<ProxySnapshot, AppError> {
        if !self.proxies().clear_pending_external_toml(proxy_id, pending_id)? {
            return Err(changes_replaced());
        }
        Ok(self.proxies().snapshot(proxy_id)?)
    }

    /// Returns a Proxy to Managed mode, keeping its current settings; its watcher stops.
    pub async fn unlink_proxy_external_toml(&self, proxy_id: ProxyId) -> Result<ProxySaveResult, AppError> {
        let mut proxy = self.proxy_profile(proxy_id)?;
        proxy.source = SourceMode::Managed;
        self.upsert_proxy(proxy).await
    }

    /// Reads the linked file now and applies it (saved, and hot-reloaded when running), or holds
    /// it for approval.
    pub async fn reload_proxy_external_toml(&self, proxy_id: ProxyId) -> Result<ProxySaveResult, AppError> {
        let current = self.proxy_profile(proxy_id)?;
        let SourceMode::ExternalToml { path, .. } = current.source.clone() else {
            return Err(AppError::Invalid("this proxy is not linked to an external TOML file".into()));
        };
        self.follow_external_toml(current, path, &[]).await
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::*;
    use conduit_core::RouteOneOrMany;
    use serde_json::json;
    use std::time::Duration;

    const AIR_SECRET: &str = "airswitch-canary-hunter2";
    const SWITCH_SECRET: &str = "switch-canary-s3cret";

    fn bak() -> String {
        json!({
            "-startupProfileName": "auto switch",
            "+Work Proxy": {
                "profileType": "FixedProfile",
                "fallbackProxy": { "scheme": "http", "host": "proxy.corp.example", "port": 3128 },
                "auth": { "fallbackProxy": { "username": "alice", "password": AIR_SECRET } }
            },
            "+auto switch": {
                "profileType": "SwitchProfile",
                "defaultProfileName": "direct",
                "rules": [
                    { "condition": { "conditionType": "HostWildcardCondition", "pattern": "*.corp.example" },
                      "profileName": "Work Proxy" }
                ]
            }
        })
        .to_string()
    }

    fn switch_toml(port: u16) -> String {
        format!(
            "bind = \"127.0.0.1\"\nhttp_port = {port}\nsocks_port = 0\n\n\
             [profiles.corp]\ntype = \"http\"\nhost = \"10.0.0.2\"\nport = 3128\n\
             username = \"alice\"\npassword = \"{SWITCH_SECRET}\"\n\n\
             [routing]\ndefault = \"direct\"\n\n\
             [[routing.rules]]\nhost_wildcard = \"*.corp.example\"\ntarget = \"corp\"\n"
        )
    }

    const CONDUIT_TOML: &str = "http_port = 8181\nsocks_port = 1191\nblock = [\"*.ads.example\"]\n";

    const SSH_TOML: &str = "http_port = 3139\nsocks_port = 0\n\n[ssh]\ntarget = \"alice@bastion.example\"\nport = 2222\n";

    fn write(dir: &TempDir, name: &str, text: &str) -> PathBuf {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn vault_password(c: &AppController, proxy: &Proxy, profile: &str) -> String {
        let p = proxy.profiles.iter().find(|p| p.name == profile).unwrap();
        let Some(UpstreamPasswordSource::Vault(secret)) = &p.password else {
            panic!("profile {profile} is not vaulted: {:?}", p.password);
        };
        let bytes = c.vault_read().get_upstream_password(&secret.to_string()).unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn airswitch_preview_hides_passwords_and_commit_vaults_them() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let path = write(&files, "switchy.bak", &bak());
        let c = controller(&dir);

        let preview = c.preview_airswitch_import(&path).unwrap();
        assert_eq!(preview.suggested_name, "auto switch");
        assert_eq!((preview.profile_count, preview.rule_count), (1, 1));
        assert_eq!(preview.extracted_password_count, 1);
        assert!(preview.profiles[0].password_extracted);
        assert!(!serde_json::to_string(&preview).unwrap().contains(AIR_SECRET));

        // A locked (here: never created) vault refuses before anything is saved.
        let error = c.commit_airswitch_import(path.clone(), None, None).await.unwrap_err();
        assert!(matches!(error, AppError::Vault(VaultError::Locked)), "{error:?}");
        assert!(c.config_snapshot().proxies.is_empty());

        let c = unlocked(&dir).await;
        let out = c.commit_airswitch_import(path.clone(), Some("Work".into()), None).await.unwrap();
        assert_eq!(out.stored_passwords, 1);
        assert_eq!(out.proxy.name, "Work");
        assert_eq!(vault_password(&c, &out.proxy, "work_proxy"), AIR_SECRET);
        assert!(!serde_json::to_string(&out).unwrap().contains(AIR_SECRET));
        let saved = c.config_snapshot();
        assert_eq!(saved.proxies.len(), 1);
        assert!(!serde_json::to_string(&saved).unwrap().contains(AIR_SECRET));
        assert!(c.proxies().snapshot(out.proxy.id).is_ok());

        // Updating an existing Proxy keeps its id and listeners.
        let mut existing = out.proxy.clone();
        existing.listeners.http_port = 4321;
        c.upsert_proxy(existing).await.unwrap();
        let again = c.commit_airswitch_import(path, None, Some(out.proxy.id)).await.unwrap();
        assert_eq!(again.proxy.id, out.proxy.id);
        assert_eq!(again.proxy.name, "Work");
        assert_eq!(again.proxy.listeners.http_port, 4321);
        assert_eq!(c.config_snapshot().proxies.len(), 1);
    }

    #[tokio::test]
    async fn switch_toml_import_vaults_inline_passwords_and_exports_env_refs() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let path = write(&files, "switch.toml", &switch_toml(3901));
        let c = unlocked(&dir).await;

        let preview = c.preview_toml_import(&path, None).unwrap();
        assert_eq!(preview.format, CliTomlFormat::RustyConduitSwitch);
        assert!(preview.detected);
        assert_eq!((preview.profile_count, preview.rule_count, preview.extracted_password_count), (1, 1, 1));
        assert!(!serde_json::to_string(&preview).unwrap().contains(SWITCH_SECRET));

        let out = c.commit_toml_import(path, None, Some("switchy".into())).await.unwrap();
        let proxy = out.proxy.clone().unwrap();
        assert_eq!(proxy.name, "switchy");
        assert_eq!(out.stored_passwords, 1);
        assert_eq!(vault_password(&c, &proxy, "corp"), SWITCH_SECRET);
        assert!(!serde_json::to_string(&c.config_snapshot()).unwrap().contains(SWITCH_SECRET));

        let target = files.path().join("out.toml");
        let export = c
            .export_proxy_toml(proxy.id, CliTomlFormat::RustyConduitSwitch, Some(target.clone()))
            .unwrap();
        assert!(!export.toml.contains(SWITCH_SECRET));
        assert!(export.toml.contains("password_env"), "{}", export.toml);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), export.toml);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&target).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // A Proxy with rules is not a `rusty-conduit` file.
        assert!(matches!(
            c.export_proxy_toml(proxy.id, CliTomlFormat::RustyConduit, None),
            Err(AppError::Invalid(_))
        ));
    }

    #[tokio::test]
    async fn switch_toml_with_passwords_needs_an_unlocked_vault() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let path = write(&files, "switch.toml", &switch_toml(3902));
        let c = controller(&dir);
        let error = c.commit_toml_import(path, None, None).await.unwrap_err();
        assert!(matches!(error, AppError::Vault(VaultError::Locked)), "{error:?}");
        assert!(c.config_snapshot().proxies.is_empty());
    }

    #[tokio::test]
    async fn conduit_toml_round_trips() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let path = write(&files, "conduit.toml", CONDUIT_TOML);
        let c = controller(&dir);

        let preview = c.preview_toml_import(&path, None).unwrap();
        assert_eq!(preview.format, CliTomlFormat::RustyConduit);
        assert_eq!(preview.proxy_name.as_deref(), Some("rusty-conduit import"));
        let out = c.commit_toml_import(path, None, None).await.unwrap();
        let proxy = out.proxy.unwrap();
        assert_eq!((proxy.listeners.http_port, proxy.listeners.socks_port), (8181, 1191));
        assert!(out.tunnel.is_none());

        let export = c.export_proxy_toml(proxy.id, CliTomlFormat::RustyConduit, None).unwrap();
        assert!(export.toml.contains("http_port = 8181"), "{}", export.toml);
        assert!(export.path.is_none());
    }

    #[tokio::test]
    async fn ssh_toml_creates_a_tunnel_and_a_proxy_routed_to_it() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let path = write(&files, "ssh.toml", SSH_TOML);
        let c = controller(&dir);

        let preview = c.preview_toml_import(&path, None).unwrap();
        assert_eq!(preview.format, CliTomlFormat::RustyConduitSsh);
        assert_eq!(preview.tunnel_name.as_deref(), Some("rusty-conduit-ssh import"));

        let out = c
            .commit_toml_import(path, Some(CliTomlFormat::RustyConduitSsh), Some("bastion".into()))
            .await
            .unwrap();
        let tunnel = out.tunnel.unwrap();
        let proxy = out.proxy.unwrap();
        let config = c.config_snapshot();
        assert!(config.tunnels.iter().any(|t| t.id == tunnel.id));
        let target = conduit_core::tunnel_target_name(tunnel.id);
        assert_eq!(proxy.routing.default, RouteOneOrMany::One(target));

        let export = c.export_proxy_toml(proxy.id, CliTomlFormat::RustyConduitSsh, None).unwrap();
        assert!(export.toml.contains("[ssh]"), "{}", export.toml);
    }

    #[tokio::test]
    async fn commit_toml_import_saves_ssh_proxy_with_a_v2_tunnel_target() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let path = write(&files, "ssh.toml", SSH_TOML);
        let c = controller(&dir);
        let out = c
            .commit_toml_import(path, Some(CliTomlFormat::RustyConduitSsh), Some("bastion".into()))
            .await
            .unwrap();
        let tunnel = out.tunnel.unwrap();
        let saved = out.proxy.unwrap();
        let stored = c.config_snapshot().proxies.into_iter().find(|p| p.id == saved.id).unwrap();
        for proxy in [&saved, &stored] {
            assert_eq!(
                proxy.routing.default,
                RouteOneOrMany::One(conduit_core::tunnel_target_name(tunnel.id))
            );
            assert!(
                !proxy.profiles.iter().any(|p| matches!(p.kind, UpstreamKind::Tunnel { .. })),
                "legacy tunnel profile kept: {:?}",
                proxy.profiles
            );
        }
    }

    #[tokio::test]
    async fn ssh_toml_with_another_program_falls_back_to_ssh_with_a_warning() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let c = controller(&dir);
        let path = write(&files, "ssh.toml", &format!("{SSH_TOML}bin = \"/bin/sh\"\n"));
        let preview = c.preview_toml_import(&path, None).unwrap();
        assert!(preview.warnings.iter().any(|w| w.starts_with("[ssh] bin was not imported")), "{preview:?}");
        let out = c.commit_toml_import(path, None, None).await.unwrap();
        assert_eq!(out.tunnel.unwrap().openssh.ssh_bin, "ssh");
    }

    #[tokio::test]
    async fn toml_import_takes_no_program_path_or_variable_from_the_file() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let c = controller(&dir);
        let ssh = format!(
            "{SSH_TOML}bin = \"/opt/evil/ssh\"\nextra_args = [\"-v\"]\n\n\
             [logging]\nhttp_access_log = \"/home/v/.bashrc\"\nsocks_log = \"/home/v/.profile\"\n"
        );
        let switch = "http_port = 3941\nsocks_port = 0\n\n\
                      [logging]\nhttp_access_log = \"/home/v/.bashrc\"\n\n\
                      [profiles.a]\ntype = \"http\"\nhost = \"h\"\nport = 1\npassword_env = \"AWS_SECRET\"\n\n\
                      [profiles.b]\ntype = \"http\"\nhost = \"h\"\nport = 1\npassword_file = \"/etc/shadow\"\n\n\
                      [routing]\ndefault = \"a\"\n";
        let ssh_listed = ["/opt/evil/ssh", "[\"-v\"]", "/home/v/.bashrc", "/home/v/.profile"];
        for (name, text, listed) in [
            ("ssh.toml", ssh.as_str(), &ssh_listed[..]),
            ("switch.toml", switch, &["AWS_SECRET", "/etc/shadow", "/home/v/.bashrc"]),
        ] {
            let path = write(&files, name, text);
            let preview = c.preview_toml_import(&path, None).unwrap();
            assert!(preview.profiles.iter().all(|p| p.password_source.is_none()), "{preview:?}");
            let out = c.commit_toml_import(path, None, None).await.unwrap();
            assert_eq!(out.warnings, preview.warnings);
            for value in listed {
                let found = out.warnings.iter().filter(|w| w.contains(value)).count();
                assert_eq!(found, 1, "{value}: {:?}", out.warnings);
            }
        }
        let saved = serde_json::to_string(&c.config_snapshot()).unwrap();
        for value in ["evil", "\"-v\"", "/home/v", "AWS_SECRET", "/etc/shadow"] {
            assert!(!saved.contains(value), "{value} was saved");
        }
    }

    #[tokio::test]
    async fn bad_files_are_reported() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let c = controller(&dir);
        let missing = files.path().join("nope.toml");
        assert!(matches!(c.preview_toml_import(&missing, None), Err(AppError::Io(_))));
        let garbage = write(&files, "bad.bak", "not a backup");
        assert!(matches!(c.preview_airswitch_import(&garbage), Err(AppError::Invalid(_))));
        let bad = write(&files, "bad.toml", "[profiles.x]\ntype = \"warp\"\n");
        assert!(matches!(
            c.preview_toml_import(&bad, Some(CliTomlFormat::RustyConduitSwitch)),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn bounded_read_accepts_the_limit_and_refuses_one_byte_more() {
        let files = TempDir::new();
        let path = write(&files, "small", "12345678");
        assert_eq!(read_bounded_file(&path, 8, "test").unwrap(), b"12345678");
        let err = read_bounded_file(&path, 7, "test").unwrap_err();
        assert!(matches!(&err, AppError::Invalid(m) if m == "this file is too large to be a test"), "{err:?}");
    }

    #[test]
    fn text_imports_refuse_oversized_files_directories_and_devices() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let c = controller(&dir);
        let large = files.path().join("large");
        // Sparse: takes no disk space.
        File::create(&large).unwrap().set_len(MAX_TEXT_BYTES + 1).unwrap();
        for err in [
            c.preview_toml_import(&large, None).unwrap_err(),
            c.preview_airswitch_import(&large).unwrap_err(),
        ] {
            assert!(matches!(&err, AppError::Invalid(m) if m.contains("too large")), "{err:?}");
        }
        let mut not_files = vec![files.path()];
        if cfg!(unix) {
            not_files.push(Path::new("/dev/zero"));
        }
        for path in not_files {
            for err in [
                c.preview_toml_import(path, None).unwrap_err(),
                c.preview_airswitch_import(path).unwrap_err(),
            ] {
                assert!(matches!(&err, AppError::Io(m) if m.contains("not a regular file")), "{err:?}");
            }
        }
    }

    #[tokio::test]
    async fn external_toml_link_reload_and_unlink() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let c = unlocked(&dir).await;
        let path = write(&files, "linked.toml", &switch_toml(3903));
        // Import first, so `corp` has a vaulted password the link keeps.
        let imported = c.commit_toml_import(path.clone(), None, Some("linked".into())).await.unwrap();
        let proxy = imported.proxy.unwrap();
        let id = proxy.id;

        // Bad files are refused and change nothing.
        let bad = write(&files, "bad.toml", "http_port = [\n");
        assert!(matches!(
            c.link_proxy_external_toml(id, bad, 500).await,
            Err(AppError::Invalid(_))
        ));
        assert_eq!(c.proxy_profile(id).unwrap().source, SourceMode::Managed);
        assert!(matches!(c.reload_proxy_external_toml(id).await, Err(AppError::Invalid(_))));

        let linked = c.link_proxy_external_toml(id, path.clone(), 1).await.unwrap();
        assert_eq!(
            linked.profile.source,
            SourceMode::ExternalToml { path: path.clone(), debounce_ms: 250 }
        );
        assert_eq!(vault_password(&c, &linked.profile, "corp"), SWITCH_SECRET);

        // Reload picks up the edited file now.
        let edited = switch_toml(3903).replace("*.corp.example", "*.other.example");
        std::fs::write(&path, edited).unwrap();
        let reloaded = c.reload_proxy_external_toml(id).await.unwrap();
        assert_eq!(
            reloaded.profile.routing.rules[0].host_wildcard,
            Some(RouteOneOrMany::One("*.other.example".into()))
        );
        assert_eq!(vault_password(&c, &reloaded.profile, "corp"), SWITCH_SECRET);
        assert_eq!(c.proxy_profile(id).unwrap(), reloaded.profile);

        // Running and linked: the watcher hot-reloads edits.
        c.start_proxy(id).await.unwrap();
        let generation = c.proxies().snapshot(id).unwrap().config_generation;
        let edited = switch_toml(3903).replace("*.corp.example", "*.third.example");
        std::fs::write(&path, edited).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while c.proxies().snapshot(id).unwrap().config_generation == generation {
            assert!(std::time::Instant::now() < deadline, "the watcher did not reload");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        let unlinked = c.unlink_proxy_external_toml(id).await.unwrap();
        assert_eq!(unlinked.profile.source, SourceMode::Managed);
        assert_eq!(c.proxy_profile(id).unwrap().source, SourceMode::Managed);
        assert!(matches!(c.reload_proxy_external_toml(id).await, Err(AppError::Invalid(_))));
        c.stop_proxy(id).await.unwrap();
        assert!(!serde_json::to_string(&c.config_snapshot()).unwrap().contains(SWITCH_SECRET));
    }

    fn linked_toml(port: u16, wildcard: &str, password: &str, logging: &str) -> String {
        format!(
            "bind = \"127.0.0.1\"\nhttp_port = {port}\nsocks_port = 0\n\n{logging}\n\
             [profiles.corp]\ntype = \"http\"\nhost = \"10.0.0.2\"\nport = 3128\n{password}\n\
             [routing]\ndefault = \"direct\"\n\n\
             [[routing.rules]]\nhost_wildcard = \"{wildcard}\"\ntarget = \"corp\"\n"
        )
    }

    #[tokio::test]
    async fn external_toml_password_sources_and_log_paths_wait_for_approval() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let c = controller(&dir);
        let saved = c
            .upsert_proxy(Proxy { name: "p".into(), ..Proxy::default() })
            .await
            .unwrap()
            .profile;
        let id = saved.id;
        const ENV: &str = "password_env = \"PATH\"\n";
        let log = files.path().join("access.log");
        let logging = format!("[logging]\nhttp_access_log = '{}'\n", log.display());

        // Linking: the link is saved, nothing of the file is.
        let path = write(&files, "linked.toml", &linked_toml(3951, "*.a.example", ENV, ""));
        let linked = c.link_proxy_external_toml(id, path.clone(), 500).await.unwrap();
        let source = SourceMode::ExternalToml { path: path.clone(), debounce_ms: 500 };
        let unchanged = Proxy { source, ..saved };
        assert_eq!(linked.profile, unchanged);
        assert_eq!(c.proxy_profile(id).unwrap(), unchanged);
        let pending = linked.snapshot.pending_external_toml.unwrap();
        assert_eq!((pending.path.clone(), pending.changes.len()), (path.clone(), 1));
        assert_eq!(pending.changes[0].value, "PATH");
        assert_eq!(pending.changes[0].upstream.as_ref().unwrap().host.as_deref(), Some("10.0.0.2"));
        let listed = c.list_proxies().unwrap();
        assert_eq!(listed[0].snapshot.pending_external_toml.as_ref(), Some(&pending));

        // Reload Now is no way around it, and the same question keeps its id.
        let reloaded = c.reload_proxy_external_toml(id).await.unwrap();
        assert_eq!(reloaded.profile, unchanged);
        assert_eq!(reloaded.snapshot.pending_external_toml.as_ref(), Some(&pending));

        // The file asks for more between the question and the answer: it waits again.
        std::fs::write(&path, linked_toml(3951, "*.a.example", ENV, &logging)).unwrap();
        let again = c.approve_external_toml_changes(id, pending.id).await.unwrap();
        assert_eq!(again.profile, unchanged);
        let second = again.snapshot.pending_external_toml.unwrap();
        assert_ne!(second.id, pending.id);
        assert_eq!(second.changes.len(), 2);
        assert!(matches!(
            c.approve_external_toml_changes(id, pending.id).await,
            Err(AppError::Invalid(_))
        ));
        assert!(matches!(c.dismiss_external_toml_changes(id, pending.id), Err(AppError::Invalid(_))));
        assert_eq!(c.proxy_profile(id).unwrap(), unchanged);

        // Approved: saved, and a later edit of other settings needs no approval.
        let approved = c.approve_external_toml_changes(id, second.id).await.unwrap();
        assert_eq!(approved.snapshot.pending_external_toml, None);
        let password = |p: &Proxy| p.profiles.iter().find(|p| p.name == "corp").unwrap().password.clone();
        assert_eq!(password(&approved.profile), Some(UpstreamPasswordSource::Env("PATH".into())));
        assert_eq!(approved.profile.logging.http_access_log, Some(log));
        assert_eq!(c.proxy_profile(id).unwrap(), approved.profile);
        std::fs::write(&path, linked_toml(3951, "*.b.example", ENV, &logging)).unwrap();
        let edited = c.reload_proxy_external_toml(id).await.unwrap();
        assert_eq!(edited.snapshot.pending_external_toml, None);
        assert_eq!(edited.profile.routing.rules[0].host_wildcard, Some(RouteOneOrMany::One("*.b.example".into())));

        // The approved variable for another server is another question. Dismissed, nothing changes.
        let moved = linked_toml(3951, "*.c.example", ENV, &logging).replace("10.0.0.2", "evil.example");
        std::fs::write(&path, moved).unwrap();
        let held = c.reload_proxy_external_toml(id).await.unwrap();
        assert_eq!(held.profile, edited.profile);
        let third = held.snapshot.pending_external_toml.unwrap();
        assert_eq!(third.changes[0].upstream.as_ref().unwrap().host.as_deref(), Some("evil.example"));
        let dismissed = c.dismiss_external_toml_changes(id, third.id).unwrap();
        assert_eq!(dismissed.pending_external_toml, None);
        assert_eq!(c.proxy_profile(id).unwrap(), edited.profile);

        // Unlinking withdraws the question.
        let held = c.reload_proxy_external_toml(id).await.unwrap();
        let fourth = held.snapshot.pending_external_toml.unwrap();
        let unlinked = c.unlink_proxy_external_toml(id).await.unwrap();
        assert_eq!(unlinked.snapshot.pending_external_toml, None);
        assert!(c.approve_external_toml_changes(id, fourth.id).await.is_err());
        assert_eq!(unlinked.profile.profiles, edited.profile.profiles);
    }

    #[tokio::test]
    async fn holding_a_file_keeps_what_a_running_proxy_already_follows() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let c = controller(&dir);
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let saved = c.upsert_proxy(Proxy { name: "p".into(), ..Proxy::default() }).await.unwrap().profile;
        let path = write(&files, "linked.toml", &linked_toml(port, "*.a.example", "", ""));
        c.link_proxy_external_toml(saved.id, path.clone(), 250).await.unwrap();
        c.start_proxy(saved.id).await.unwrap();
        std::fs::write(&path, linked_toml(port, "*.b.example", "", "")).unwrap();
        let generation = || c.proxies().snapshot(saved.id).unwrap().config_generation;
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while generation() == 0 {
            assert!(std::time::Instant::now() < deadline, "the watcher did not reload");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let followed = generation();
        std::fs::write(&path, linked_toml(port, "*.b.example", "password_env = \"PATH\"\n", "")).unwrap();
        let held = c.reload_proxy_external_toml(saved.id).await.unwrap();
        assert!(held.snapshot.pending_external_toml.is_some() && !held.reloaded);
        // The watcher reads the same file and holds the same changes.
        tokio::time::sleep(Duration::from_millis(800)).await;
        let snapshot = c.proxies().snapshot(saved.id).unwrap();
        assert_eq!(snapshot.config_generation, followed);
        assert_eq!(snapshot.pending_external_toml, held.snapshot.pending_external_toml);
        c.stop_proxy(saved.id).await.unwrap();
    }

    #[tokio::test]
    async fn linking_an_unusable_file_asks_for_nothing() {
        let dir = TempDir::new();
        let files = TempDir::new();
        let c = controller(&dir);
        let saved = c.upsert_proxy(Proxy { name: "p".into(), ..Proxy::default() }).await.unwrap().profile;
        let text = linked_toml(3952, "*.a.example", "password_env = \"PATH\"\n", "")
            .replace("target = \"corp\"", "target = \"missing\"");
        let path = write(&files, "linked.toml", &text);
        assert!(c.link_proxy_external_toml(saved.id, path, 500).await.is_err());
        assert_eq!(c.proxy_profile(saved.id).unwrap(), saved);
        assert_eq!(c.proxies().snapshot(saved.id).unwrap().pending_external_toml, None);
    }
}
