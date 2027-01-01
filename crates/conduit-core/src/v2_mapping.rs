//! `conduit-core` — mapping a v2 [`Tunnel`] / [`Proxy`] into engine option types.
//!
//! A [`Tunnel`] maps into the same [`EngineConfig`] the v1 session path uses, with the forward
//! listener switched off. A [`Proxy`] maps into a [`RoutingInput`] (profiles, routing tables,
//! global filter, listeners, keepalive, connect timeout), [`ServerOptions`] for its listeners,
//! and optional [`MitmOptions`]. An [`UpstreamKind::Tunnel`] profile becomes
//! [`ProfileType::External`]: the runtime registers the Tunnel's dialer under that name.
//! Vaulted upstream passwords are resolved by the runtime and passed in; this crate never
//! touches the vault.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;

use rusty_conduit_engine::blocklist::{BlocklistPolicy, Blocklists};
use rusty_conduit_engine::logging::{LogFormat, LogLevel};
use rusty_conduit_engine::mitm::{MitmOptions, UpstreamTlsVerification};
use rusty_conduit_engine::net::KeepaliveSettings;
use rusty_conduit_engine::routing::{ProfileConfig, ProfileType, RoutingInput};
use rusty_conduit_engine::server::ServerOptions;
use rusty_conduit_engine::filter::{private_network_rules, HostFilter};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::mapping::{host_filter, mitm_bypass_hosts, mitm_upstream_tls, parse_rules};
use crate::model::SecretRef;
use crate::v2_model::{
    GlobalFilterConfig, Proxy, RouteOneOrMany, RoutingTable, TargetRef, Tunnel, TunnelId, UpstreamKind,
    UpstreamPasswordSource, UpstreamProfile,
};
use crate::{EngineConfig, MappingError, SshIpVersion};

/// Compile a [`Tunnel`]'s forward allow/block rules into a [`HostFilter`]. Always active even
/// when `tunnel.forward.enabled == false` so Proxy traffic routed through the tunnel is filtered.
pub fn tunnel_forward_filter(tunnel: &Tunnel) -> Result<Option<HostFilter>, MappingError> {
    Ok(host_filter(
        parse_rules("forward", &tunnel.forward.allow)?,
        parse_rules("forward", &tunnel.forward.block)?,
    ))
}

/// Map a [`Tunnel`] into an [`EngineConfig`]: forward listener (when enabled), always-compiled
/// forward filter, conditional MITM (only when `forward.enabled && tunnel.mitm.is_some()`),
/// reverse listeners, keepalive, logging, and SSH IP version.
pub fn tunnel_to_engine_config(tunnel: &Tunnel) -> Result<EngineConfig, MappingError> {
    if tunnel.hops.is_empty() {
        return Err(MappingError::NoHops);
    }
    let forward = &tunnel.forward;
    let forward_filter = tunnel_forward_filter(tunnel)?;
    let reverse = &tunnel.reverse;
    let reverse_filter = host_filter(
        parse_rules("reverse", &reverse.reverse_allow)?,
        parse_rules("reverse", &reverse.reverse_block)?,
    );
    let ssh_ip_version = SshIpVersion::from_str(&tunnel.keepalive.ip_version)
        .map_err(MappingError::InvalidIpVersion)?;
    let log_level =
        LogLevel::from_str(&tunnel.logging.level).map_err(MappingError::InvalidLogLevel)?;
    let log_format =
        LogFormat::from_str(&tunnel.logging.format).map_err(MappingError::InvalidLogFormat)?;

    let k = &tunnel.keepalive;
    let keepalive = (!k.tcp_keepalive.is_zero()).then_some(KeepaliveSettings {
        idle: k.tcp_keepalive,
        interval: k.tcp_keepalive_interval,
        retries: k.tcp_keepalive_retries,
    });
    let (http_port, socks_port) = forward.effective_ports();
    let (reverse_http_port, reverse_socks_port) = reverse.effective_ports();
    let mitm_enabled = forward.enabled && tunnel.mitm.is_some();
    let defaults = MitmOptions::default();
    let mitm_options = {
        let mut mitm_options = MitmOptions::default();
        mitm_options.ca = None;
        mitm_options.passphrase = None;
        mitm_options.passphrase_file = None;
        mitm_options.cert_ttl = if mitm_enabled {
            tunnel.mitm.as_ref().map_or(defaults.cert_ttl, |m| m.cert_ttl)
        } else {
            defaults.cert_ttl
        };
        mitm_options.cert_cache_max = if mitm_enabled {
            tunnel.mitm.as_ref().map_or(defaults.cert_cache_max, |m| m.cert_cache_max_entries)
        } else {
            defaults.cert_cache_max
        };
        mitm_options.upstream_tls = match &tunnel.mitm {
            Some(m) if mitm_enabled => mitm_upstream_tls(m)?,
            _ => UpstreamTlsVerification::Strict,
        };
        mitm_options.bypass_hosts = match &tunnel.mitm {
            Some(m) if mitm_enabled => mitm_bypass_hosts(m)?,
            _ => Vec::new(),
        };
        mitm_options
    };
    Ok(EngineConfig {
        forward_server: {
            let mut server_options = ServerOptions::default();
            server_options.bind = forward.bind;
            server_options.http_port = http_port;
            server_options.socks_port = socks_port;
            server_options.max_connections = forward.max_connections;
            server_options.keepalive = keepalive;
            server_options
        },
        forward_enabled: http_port != 0 || socks_port != 0,
        forward_filter,
        reverse_bind: reverse.reverse_bind,
        reverse_http_port,
        reverse_socks_port,
        reverse_max_connections: reverse
            .reverse_max_connections
            .unwrap_or(forward.max_connections),
        reverse_enabled: reverse_http_port != 0 || reverse_socks_port != 0,
        reverse_filter,
        keepalive,
        mitm_enabled,
        mitm_options,
        socks_block_web: tunnel.socks_block_web,
        log_level,
        log_format,
        http_access_log: tunnel.logging.http_access_log.clone(),
        socks_log: tunnel.logging.socks_log.clone(),
        ssh_ip_version,
    })
}

/// The Proxy's TCP keepalive (`None` when `tcp_keepalive` is `0`).
fn proxy_keepalive(proxy: &Proxy) -> Option<KeepaliveSettings> {
    let n = &proxy.network;
    (!n.tcp_keepalive.is_zero()).then_some(KeepaliveSettings {
        idle: n.tcp_keepalive,
        interval: n.tcp_keepalive_interval,
        retries: n.tcp_keepalive_retries,
    })
}

/// Map a Proxy's listeners and network keepalive into engine [`ServerOptions`].
pub fn proxy_server_options(proxy: &Proxy) -> ServerOptions {
    let l = &proxy.listeners;
    {
        let mut server_options = ServerOptions::default();
        server_options.bind = l.bind;
        server_options.http_port = l.http_port;
        server_options.socks_port = l.socks_port;
        server_options.max_connections = l.max_connections;
        server_options.keepalive = proxy_keepalive(proxy);
        server_options
    }
}

/// Map a Proxy's MITM settings into [`MitmOptions`] (`Ok(None)` when MITM is off). `ca` is
/// always `None`: the runtime loads the CA in memory from the vault. Fails on a malformed
/// `insecure_hosts` rule in `Allowlist` mode or a malformed `bypass_hosts` rule.
pub fn proxy_mitm_options(proxy: &Proxy) -> Result<Option<MitmOptions>, MappingError> {
    proxy
        .mitm
        .as_ref()
        .map(|m| {
            Ok({
                let mut mitm_options = MitmOptions::default();
                mitm_options.ca = None;
                mitm_options.passphrase = None;
                mitm_options.passphrase_file = None;
                mitm_options.cert_ttl = m.cert_ttl;
                mitm_options.cert_cache_max = m.cert_cache_max_entries;
                mitm_options.upstream_tls = mitm_upstream_tls(m)?;
                mitm_options.bypass_hosts = mitm_bypass_hosts(m)?;
                mitm_options
            })
        })
        .transpose()
}

fn push_target_refs(target: &RouteOneOrMany<String>, out: &mut Vec<TargetRef>) {
    for raw in target.as_slice() {
        let parsed = TargetRef::parse(raw);
        if !out.contains(&parsed) {
            out.push(parsed);
        }
    }
}

fn push_table_refs(table: &RoutingTable, out: &mut Vec<TargetRef>) {
    if let Some(default) = &table.default {
        push_target_refs(default, out);
    }
    for rule in &table.rules {
        push_target_refs(&rule.target, out);
    }
}

/// Every distinct [`TargetRef`] referenced by a Proxy's routing tables (unified, HTTP, and SOCKS
/// defaults and rules) and composite upstream profiles, in encounter order.
pub fn proxy_referenced_targets(proxy: &Proxy) -> Vec<TargetRef> {
    let mut out = Vec::new();
    push_target_refs(&proxy.routing.default, &mut out);
    for rule in &proxy.routing.rules {
        push_target_refs(&rule.target, &mut out);
    }
    if let Some(http) = &proxy.routing.http {
        push_table_refs(http, &mut out);
    }
    if let Some(socks) = &proxy.routing.socks {
        push_table_refs(socks, &mut out);
    }
    for p in &proxy.profiles {
        if let UpstreamKind::Composite { http, https, fallback } = &p.kind {
            for slot in [http, https, fallback] {
                if !slot.is_empty() {
                    let parsed = TargetRef::parse(slot);
                    if !out.contains(&parsed) {
                        out.push(parsed);
                    }
                }
            }
        }
    }
    out
}

/// Every distinct Tunnel the Proxy routes through (via `UpstreamKind::Tunnel` profiles or
/// `@tunnel:<id>` / `@forward:<tid>:<fid>` routing targets), in encounter order.
pub fn proxy_referenced_tunnels(proxy: &Proxy) -> Vec<TunnelId> {
    let mut out = Vec::new();
    for p in &proxy.profiles {
        if let UpstreamKind::Tunnel { tunnel_id } = p.kind {
            if !out.contains(&tunnel_id) {
                out.push(tunnel_id);
            }
        }
    }
    for target in proxy_referenced_targets(proxy) {
        let tunnel_id = match target {
            TargetRef::Tunnel(id) | TargetRef::TunnelForward { tunnel_id: id, .. } => id,
            _ => continue,
        };
        if !out.contains(&tunnel_id) {
            out.push(tunnel_id);
        }
    }
    out
}

/// Every distinct `(TunnelId, forward Uuid)` referenced via `@forward:<tid>:<fid>` in `proxy`.
pub fn proxy_referenced_forwards(proxy: &Proxy) -> Vec<(TunnelId, Uuid)> {
    let mut out = Vec::new();
    for target in proxy_referenced_targets(proxy) {
        if let TargetRef::TunnelForward { tunnel_id, forward_id } = target {
            let pair = (tunnel_id, forward_id);
            if !out.contains(&pair) {
                out.push(pair);
            }
        }
    }
    out
}

/// `(profile name, vault SecretRef)` for every profile whose password lives in the vault.
pub fn proxy_vault_secret_refs(proxy: &Proxy) -> Vec<(String, SecretRef)> {
    proxy
        .profiles
        .iter()
        .filter_map(|p| match &p.password {
            Some(UpstreamPasswordSource::Vault(secret)) => Some((p.name.clone(), secret.clone())),
            _ => None,
        })
        .collect()
}

/// Convert a Proxy's [`GlobalFilterConfig`] into an engine [`HostFilter`].
///
/// `BlockExcept` without block rules blocks nothing by itself, so it maps to no filter: its
/// `allow` rules are only exceptions and never become an allowlist.
pub fn global_filter(filter: &GlobalFilterConfig) -> Result<Option<HostFilter>, MappingError> {
    Ok(match filter {
        GlobalFilterConfig::Off => None,
        GlobalFilterConfig::Allow(rules) => {
            HostFilter::from_lists(parse_rules("filter", rules)?, Vec::new())
        }
        GlobalFilterConfig::Block(rules) => {
            HostFilter::from_lists(Vec::new(), parse_rules("filter", rules)?)
        }
        GlobalFilterConfig::BlockExcept { block, allow } => HostFilter::from_lists_with_blocklists(
            parse_rules("filter_allow", allow)?,
            parse_rules("filter_block", block)?,
        ),
    })
}

/// A Proxy's [`GlobalFilterConfig`], plus the private networks as block rules when
/// `block_private_networks` is on. As in the CLIs' `--block-private`, those turn the `allow`
/// rules of any mode into exceptions: an allowlist then no longer denies public destinations.
pub fn proxy_filter(proxy: &Proxy) -> Result<Option<HostFilter>, MappingError> {
    if !proxy.block_private_networks {
        return global_filter(&proxy.filter);
    }
    let none: &[String] = &[];
    let (allow, block) = match &proxy.filter {
        GlobalFilterConfig::Off => (none, none),
        GlobalFilterConfig::Allow(allow) => (allow.as_slice(), none),
        GlobalFilterConfig::Block(block) => (none, block.as_slice()),
        GlobalFilterConfig::BlockExcept { block, allow } => (allow.as_slice(), block.as_slice()),
    };
    let allow = parse_rules("filter_allow", allow)?;
    let mut block = parse_rules("filter_block", block)?;
    block.extend(private_network_rules());
    Ok(HostFilter::from_lists(allow, block))
}

/// A Proxy's view of the shared blocklists, or `None` when it uses none.
///
/// The `allow` rules of a [`GlobalFilterConfig::BlockExcept`] filter are exceptions to the lists
/// too. Ids that `lists` does not hold are left out.
pub fn proxy_blocklist_policy(
    proxy: &Proxy,
    lists: &Arc<Blocklists>,
) -> Result<Option<BlocklistPolicy>, MappingError> {
    if proxy.block_lists.is_empty() {
        return Ok(None);
    }
    let known: Vec<&String> =
        proxy.block_lists.iter().filter(|id| lists.names().contains(id)).collect();
    let policy = BlocklistPolicy::new(Arc::clone(lists), &known)
        .expect("only names the lists hold are selected");
    let exceptions = match &proxy.filter {
        GlobalFilterConfig::BlockExcept { allow, .. } => parse_rules("filter_allow", allow)?,
        _ => Vec::new(),
    };
    Ok(Some(policy.with_exceptions(exceptions)))
}

fn non_empty(s: &str) -> Option<String> {
    (!s.is_empty()).then(|| s.to_string())
}

/// Convert one [`UpstreamProfile`] into an engine [`ProfileConfig`]. With `passwords = None`
/// (validation), vaulted passwords are left unset instead of required.
fn profile_config(
    p: &UpstreamProfile,
    passwords: Option<&BTreeMap<String, Zeroizing<String>>>,
) -> Result<ProfileConfig, MappingError> {
    let kind = match &p.kind {
        UpstreamKind::Http => ProfileType::Http,
        UpstreamKind::Https { .. } => ProfileType::Https,
        UpstreamKind::Socks5 => ProfileType::Socks5,
        UpstreamKind::Socks4a => ProfileType::Socks4a,
        UpstreamKind::Composite { .. } => ProfileType::Composite,
        UpstreamKind::Tunnel { .. } => ProfileType::External,
    };
    let mut cfg = ProfileConfig::of_kind(kind);
    cfg.bypass = p.bypass.clone();
    match &p.kind {
        UpstreamKind::Tunnel { .. } => return Ok(cfg),
        UpstreamKind::Composite { http, https, fallback } => {
            cfg.http_proxy = non_empty(http);
            cfg.https_proxy = non_empty(https);
            cfg.fallback_proxy = non_empty(fallback);
            return Ok(cfg);
        }
        UpstreamKind::Https { tls_insecure_skip_verify } => {
            cfg.tls_insecure_skip_verify = *tls_insecure_skip_verify;
        }
        _ => {}
    }
    cfg.host = p.host.clone();
    cfg.port = p.port;
    cfg.username = p.username.clone();
    match &p.password {
        None => {}
        Some(UpstreamPasswordSource::Env(var)) => cfg.password_env = Some(var.clone()),
        Some(UpstreamPasswordSource::File(path)) => cfg.password_file = Some(path.clone()),
        Some(UpstreamPasswordSource::Vault(_)) => {
            if let Some(passwords) = passwords {
                let pw = passwords.get(&p.name).ok_or_else(|| {
                    MappingError::MissingUpstreamPassword { profile: p.name.clone() }
                })?;
                cfg.password = Some(pw.as_str().to_string());
            }
        }
    }
    Ok(cfg)
}

/// Shared builder for [`proxy_to_routing_input`] and `validate_proxy`.
pub(crate) fn build_routing_input(
    proxy: &Proxy,
    passwords: Option<&BTreeMap<String, Zeroizing<String>>>,
    extra_listeners: &[SocketAddr],
) -> Result<RoutingInput, MappingError> {
    let mut profiles = BTreeMap::new();
    for p in &proxy.profiles {
        profiles.insert(p.name.clone(), profile_config(p, passwords)?);
    }
    for target in proxy_referenced_targets(proxy) {
        if matches!(target, TargetRef::Tunnel(_) | TargetRef::TunnelForward { .. }) {
            profiles
                .entry(target.to_wire())
                .or_insert_with(|| ProfileConfig::of_kind(ProfileType::External));
        }
    }
    let mut listeners = proxy_server_options(proxy).listeners();
    listeners.extend_from_slice(extra_listeners);
    Ok({
        let mut routing_input = RoutingInput::default();
        routing_input.profiles = profiles;
        routing_input.routing = proxy.routing.clone();
        routing_input.filter = proxy_filter(proxy)?;
        routing_input.mitm_enabled = proxy.mitm.is_some();
        routing_input.listeners = listeners;
        routing_input.keepalive = proxy_keepalive(proxy);
        routing_input.connect_timeout = proxy.network.connect_timeout;
        routing_input
    })
}

/// Map a [`Proxy`] into an engine [`RoutingInput`].
///
/// `resolved_passwords` maps profile name → password for every profile whose password is
/// vaulted (see [`proxy_vault_secret_refs`]); a missing entry is
/// [`MappingError::MissingUpstreamPassword`]. `extra_listeners` (other Proxies' listeners and
/// Tunnel reverse listeners) join the Proxy's own listeners for self-loop detection.
pub fn proxy_to_routing_input(
    proxy: &Proxy,
    resolved_passwords: &BTreeMap<String, Zeroizing<String>>,
    extra_listeners: &[SocketAddr],
) -> Result<RoutingInput, MappingError> {
    build_routing_input(proxy, Some(resolved_passwords), extra_listeners)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{HopEntry, HostProfile, MitmConfig, MitmUpstreamTlsMode, ReverseConfig};
    use crate::rule_to_target;
    use crate::v2_model::RoutingTablesConfig;
    use rusty_conduit_engine::filter::FilterRule;
    use std::net::{IpAddr, Ipv4Addr};
    use std::path::PathBuf;
    use std::time::Duration;

    fn hop() -> HopEntry {
        HopEntry {
            allow_kbd_interactive: false,
            hop_id: "t".into(),
            name: "t".into(),
            host: HostProfile { host: "10.0.0.1".into(), user: "root".into(), ..Default::default() },
        }
    }

    fn upstream(name: &str, kind: UpstreamKind) -> UpstreamProfile {
        UpstreamProfile {
            name: name.into(),
            kind,
            host: Some("proxy.example".into()),
            port: Some(8080),
            username: Some("me".into()),
            password: None,
            bypass: Vec::new(),
            color: None,
        }
    }

    #[test]
    fn tunnel_maps_reverse_with_forward_off() {
        let tunnel = Tunnel {
            name: "t".into(),
            hops: vec![hop()],
            reverse: ReverseConfig {
                enabled: true,
                reverse_http_port: 8888,
                reverse_socks_port: 8888,
                reverse_block: vec!["evil.example".into()],
                ..ReverseConfig::default()
            },
            ..Tunnel::default()
        };
        let cfg = tunnel_to_engine_config(&tunnel).unwrap();
        assert!(!cfg.forward_enabled);
        assert_eq!((cfg.forward_server.http_port, cfg.forward_server.socks_port), (0, 0));
        assert!(cfg.reverse_enabled);
        assert!(cfg.is_reverse_multiplexed());
        assert_eq!(
            cfg.reverse_filter,
            Some(HostFilter::Block(vec![FilterRule::from_str("evil.example").unwrap()]))
        );
        assert!(!cfg.mitm_enabled);
        assert!(cfg.mitm_options.ca.is_none());
        assert_eq!(cfg.ssh_ip_version, SshIpVersion::from_str(&tunnel.keepalive.ip_version).unwrap());
        assert!(cfg.keepalive.is_some());
    }

    #[test]
    fn tunnel_without_hops_is_rejected() {
        assert!(matches!(tunnel_to_engine_config(&Tunnel::default()), Err(MappingError::NoHops)));
    }

    #[test]
    fn tunnel_bad_ip_version_is_rejected() {
        let mut tunnel = Tunnel { hops: vec![hop()], ..Tunnel::default() };
        tunnel.keepalive.ip_version = "7".into();
        assert!(matches!(
            tunnel_to_engine_config(&tunnel),
            Err(MappingError::InvalidIpVersion(_))
        ));
    }

    #[test]
    fn server_and_mitm_options() {
        let mut proxy = Proxy::default();
        proxy.listeners.http_port = 8080;
        proxy.listeners.socks_port = 8080;
        let opts = proxy_server_options(&proxy);
        assert!(opts.is_multiplexed());
        assert_eq!(opts.listeners(), vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8080)]);
        assert_eq!(opts.keepalive.unwrap().idle, Duration::from_secs(60));
        proxy.network.tcp_keepalive = Duration::ZERO;
        assert!(proxy_server_options(&proxy).keepalive.is_none());

        assert!(proxy_mitm_options(&proxy).unwrap().is_none());
        proxy.mitm = Some(MitmConfig {
            cert_ttl: Duration::from_secs(3600),
            cert_cache_max_entries: 7,
            ..MitmConfig::default()
        });
        let mitm = proxy_mitm_options(&proxy).unwrap().unwrap();
        assert!(mitm.ca.is_none());
        assert_eq!(mitm.cert_ttl, Duration::from_secs(3600));
        assert_eq!(mitm.cert_cache_max, 7);
        assert_eq!(mitm.upstream_tls, UpstreamTlsVerification::Strict);
    }

    #[test]
    fn proxy_mitm_options_map_each_upstream_tls_mode() {
        let mut proxy = Proxy::default();
        let base = MitmConfig {
            insecure_hosts: vec!["localhost".into(), "*.corp.local".into(), "10.0.0.0/8".into()],
            ..MitmConfig::default()
        };
        let tls = |proxy: &Proxy| proxy_mitm_options(proxy).unwrap().unwrap().upstream_tls;

        proxy.mitm = Some(MitmConfig { upstream_tls_mode: MitmUpstreamTlsMode::Allowlist, ..base.clone() });
        assert_eq!(
            tls(&proxy),
            UpstreamTlsVerification::AllowInsecureHosts(vec![
                FilterRule::from_str("localhost").unwrap(),
                FilterRule::from_str("*.corp.local").unwrap(),
                FilterRule::from_str("10.0.0.0/8").unwrap(),
            ])
        );
        proxy.mitm = Some(MitmConfig {
            upstream_tls_mode: MitmUpstreamTlsMode::Allowlist,
            insecure_hosts: Vec::new(),
            ..base.clone()
        });
        assert_eq!(tls(&proxy), UpstreamTlsVerification::Strict);
        proxy.mitm = Some(MitmConfig { upstream_tls_mode: MitmUpstreamTlsMode::InsecureAll, ..base.clone() });
        assert_eq!(tls(&proxy), UpstreamTlsVerification::InsecureAll);
        // Strict ignores a leftover list.
        proxy.mitm = Some(base.clone());
        assert_eq!(tls(&proxy), UpstreamTlsVerification::Strict);

        proxy.mitm = Some(MitmConfig {
            upstream_tls_mode: MitmUpstreamTlsMode::Allowlist,
            insecure_hosts: vec!["bad rule with spaces".into()],
            ..base
        });
        assert!(matches!(
            proxy_mitm_options(&proxy),
            Err(MappingError::InvalidFilterRule { scope: "mitm_insecure_hosts", .. })
        ));
    }

    #[test]
    fn tunnel_maps_upstream_tls_only_while_mitm_is_active() {
        let mut tunnel = Tunnel {
            name: "t".into(),
            hops: vec![hop()],
            mitm: Some(MitmConfig {
                upstream_tls_mode: MitmUpstreamTlsMode::InsecureAll,
                ..MitmConfig::default()
            }),
            ..Tunnel::default()
        };
        tunnel.mitm.as_mut().unwrap().bypass_hosts = vec!["*.bank.example".into()];
        tunnel.forward.enabled = false;
        let cfg = tunnel_to_engine_config(&tunnel).unwrap();
        assert_eq!(cfg.mitm_options.upstream_tls, UpstreamTlsVerification::Strict);
        assert!(cfg.mitm_options.bypass_hosts.is_empty());
        tunnel.forward.enabled = true;
        tunnel.forward.http_port = 8128;
        let cfg = tunnel_to_engine_config(&tunnel).unwrap();
        assert_eq!(cfg.mitm_options.upstream_tls, UpstreamTlsVerification::InsecureAll);
        assert_eq!(cfg.mitm_options.bypass_hosts, vec![FilterRule::from_str("*.bank.example").unwrap()]);
    }

    #[test]
    fn proxy_maps_mitm_bypass_hosts() {
        let mut proxy = Proxy { name: "p".into(), ..Proxy::default() };
        proxy.mitm = Some(MitmConfig {
            bypass_hosts: vec!["*.bank.example".into(), "10.0.0.0/8".into()],
            ..MitmConfig::default()
        });
        assert_eq!(
            proxy_mitm_options(&proxy).unwrap().unwrap().bypass_hosts,
            vec![FilterRule::from_str("*.bank.example").unwrap(), FilterRule::from_str("10.0.0.0/8").unwrap()]
        );
        proxy.mitm.as_mut().unwrap().bypass_hosts.push("bad rule".into());
        assert!(matches!(
            proxy_mitm_options(&proxy),
            Err(MappingError::InvalidFilterRule { scope: "mitm_bypass_hosts", .. })
        ));
    }

    fn full_proxy() -> (Proxy, TunnelId, SecretRef) {
        let tunnel_id = TunnelId::new();
        let secret = SecretRef::new();
        let mut vaulted = upstream("vaulted", UpstreamKind::Http);
        vaulted.password = Some(UpstreamPasswordSource::Vault(secret.clone()));
        let mut env = upstream("env", UpstreamKind::Socks5);
        env.password = Some(UpstreamPasswordSource::Env("PW".into()));
        let mut file = upstream("file", UpstreamKind::Socks4a);
        file.password = Some(UpstreamPasswordSource::File(PathBuf::from("/run/pw")));
        let mut https = upstream("https", UpstreamKind::Https { tls_insecure_skip_verify: true });
        https.bypass = vec!["localhost".into()];
        let ssh = upstream("ssh", UpstreamKind::Tunnel { tunnel_id });
        let ssh2 = upstream("ssh2", UpstreamKind::Tunnel { tunnel_id });
        let composite = upstream(
            "split",
            UpstreamKind::Composite { http: "vaulted".into(), https: "".into(), fallback: "ssh".into() },
        );
        let proxy = Proxy {
            name: "p".into(),
            profiles: vec![vaulted, env, file, https, ssh, ssh2, composite],
            filter: GlobalFilterConfig::Allow(vec!["example.com".into()]),
            ..Proxy::default()
        };
        (proxy, tunnel_id, secret)
    }

    #[test]
    fn maps_every_upstream_kind() {
        let (proxy, tunnel_id, secret) = full_proxy();
        let mut pw = BTreeMap::new();
        pw.insert("vaulted".to_string(), Zeroizing::new("s3cret".to_string()));
        let input = proxy_to_routing_input(&proxy, &pw, &[]).unwrap();
        let p = &input.profiles;
        assert_eq!(p["vaulted"].kind, ProfileType::Http);
        assert_eq!(p["vaulted"].password.as_deref(), Some("s3cret"));
        assert_eq!(p["vaulted"].host.as_deref(), Some("proxy.example"));
        assert_eq!(p["vaulted"].port, Some(8080));
        assert_eq!(p["vaulted"].username.as_deref(), Some("me"));
        assert_eq!(p["env"].kind, ProfileType::Socks5);
        assert_eq!(p["env"].password_env.as_deref(), Some("PW"));
        assert_eq!(p["file"].kind, ProfileType::Socks4a);
        assert_eq!(p["file"].password_file, Some(PathBuf::from("/run/pw")));
        assert_eq!(p["https"].kind, ProfileType::Https);
        assert!(p["https"].tls_insecure_skip_verify);
        assert_eq!(p["https"].bypass, vec!["localhost".to_string()]);
        assert_eq!(p["ssh"].kind, ProfileType::External);
        assert!(p["ssh"].host.is_none() && p["ssh"].port.is_none());
        assert_eq!(p["split"].kind, ProfileType::Composite);
        assert_eq!(p["split"].http_proxy.as_deref(), Some("vaulted"));
        assert_eq!(p["split"].https_proxy, None);
        assert_eq!(p["split"].fallback_proxy.as_deref(), Some("ssh"));
        assert!(p["split"].host.is_none());
        assert!(input.validate().is_ok());

        assert_eq!(proxy_referenced_tunnels(&proxy), vec![tunnel_id]);
        assert_eq!(proxy_vault_secret_refs(&proxy), vec![("vaulted".to_string(), secret)]);
    }

    #[test]
    fn missing_vault_password_is_an_error() {
        let (proxy, _, _) = full_proxy();
        assert!(matches!(
            proxy_to_routing_input(&proxy, &BTreeMap::new(), &[]),
            Err(MappingError::MissingUpstreamPassword { profile }) if profile == "vaulted"
        ));
    }

    #[test]
    fn listeners_keepalive_timeout_and_mitm_flag() {
        let mut proxy = Proxy::default();
        proxy.network.connect_timeout = Duration::from_secs(3);
        proxy.mitm = Some(MitmConfig::default());
        let extra = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 9999);
        let input = proxy_to_routing_input(&proxy, &BTreeMap::new(), &[extra]).unwrap();
        let lo = IpAddr::V4(Ipv4Addr::LOCALHOST);
        assert_eq!(
            input.listeners,
            vec![SocketAddr::new(lo, 3128), SocketAddr::new(lo, 1080), extra]
        );
        assert_eq!(input.connect_timeout, Duration::from_secs(3));
        assert!(input.mitm_enabled);
        assert_eq!(input.keepalive.unwrap().retries, 5);
        assert_eq!(input.filter, None);
    }

    /// The catalogue's lists, with one blocked name in each of two lists.
    fn shared_lists() -> Arc<Blocklists> {
        let lists = Blocklists::new(crate::block_list_ids()).unwrap();
        let index = |id: &str| lists.names().iter().position(|name| name == id).unwrap();
        lists.update(vec![
            (index("hagezi-pro"), Some(lists.parse("ads.example\n"))),
            (index("hagezi-social"), Some(lists.parse("social.example\n"))),
        ]);
        Arc::new(lists)
    }

    fn proxy_with_lists(ids: &[&str], filter: GlobalFilterConfig) -> Proxy {
        let block_lists = ids.iter().map(|id| id.to_string()).collect();
        Proxy { block_lists, filter, ..Proxy::default() }
    }

    #[test]
    fn exceptions_only_never_deny_an_unrelated_host() {
        let filter = GlobalFilterConfig::BlockExcept {
            block: Vec::new(),
            allow: vec!["ok.example".into()],
        };
        assert_eq!(global_filter(&filter).unwrap(), None);
        let proxy = proxy_with_lists(&["hagezi-pro"], filter);
        let input = proxy_to_routing_input(&proxy, &BTreeMap::new(), &[]).unwrap();
        assert_eq!(input.filter, None);
        let policy = proxy_blocklist_policy(&proxy, &shared_lists()).unwrap().unwrap();
        assert!(policy.check_host("unrelated.example").is_ok());
        assert!(policy.check_host("ads.example").is_err());
    }

    #[test]
    fn block_except_keeps_its_own_block_rules() {
        let filter = GlobalFilterConfig::BlockExcept {
            block: vec!["*.example".into()],
            allow: vec!["ok.example".into()],
        };
        assert!(matches!(
            global_filter(&filter).unwrap(),
            Some(HostFilter::BlockExcept { block, allow }) if block.len() == 1 && allow.len() == 1
        ));
    }

    #[test]
    fn an_exception_wins_over_a_blocklist() {
        let lists = shared_lists();
        let ids = ["hagezi-pro", "hagezi-social"];
        let filter = GlobalFilterConfig::BlockExcept {
            block: Vec::new(),
            allow: vec!["ads.example".into()],
        };
        let policy = proxy_blocklist_policy(&proxy_with_lists(&ids, filter), &lists);
        let policy = policy.unwrap().unwrap();
        assert!(policy.check_host("ads.example").is_ok());
        assert_eq!(policy.blocked_by("social.example"), ["hagezi-social"]);

        let bad = GlobalFilterConfig::BlockExcept { block: Vec::new(), allow: vec!["".into()] };
        assert!(matches!(
            proxy_blocklist_policy(&proxy_with_lists(&ids, bad), &lists),
            Err(MappingError::InvalidFilterRule { scope: "filter_allow", .. })
        ));
    }

    #[test]
    fn proxies_sharing_the_lists_use_only_their_own() {
        let lists = shared_lists();
        let policy = |ids: &[&str]| {
            proxy_blocklist_policy(&proxy_with_lists(ids, GlobalFilterConfig::Off), &lists).unwrap()
        };
        assert!(policy(&[]).is_none());
        // An id the lists do not hold is left out.
        let (a, b) = (policy(&["hagezi-pro", "gone"]).unwrap(), policy(&["hagezi-social"]).unwrap());
        assert!(Arc::ptr_eq(a.lists(), b.lists()));
        assert!(a.check_host("ads.example").is_err() && a.check_host("social.example").is_ok());
        assert!(b.check_host("ads.example").is_ok() && b.check_host("social.example").is_err());
    }

    #[test]
    fn block_private_networks_adds_block_rules_to_every_mode() {
        let rules = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
        // (filter, private host, allowed private host, public host)
        let cases = [
            (GlobalFilterConfig::Off, [false, false, true]),
            (GlobalFilterConfig::Block(rules(&["ads.example"])), [false, false, true]),
            (
                GlobalFilterConfig::BlockExcept { block: Vec::new(), allow: rules(&["10.0.0.5"]) },
                [false, true, true],
            ),
            (GlobalFilterConfig::Allow(rules(&["10.0.0.5"])), [false, true, true]),
        ];
        for (filter, expected) in cases {
            let mut proxy = Proxy { filter, block_private_networks: true, ..Proxy::default() };
            let input = proxy_to_routing_input(&proxy, &BTreeMap::new(), &[]).unwrap();
            let active = input.filter.expect("the preset is a filter");
            let allowed =
                ["192.168.1.1", "10.0.0.5", "example.com"].map(|h| active.check_host(h).is_ok());
            assert_eq!(allowed, expected, "{:?}", proxy.filter);

            proxy.block_private_networks = false;
            assert_eq!(proxy_filter(&proxy).unwrap(), global_filter(&proxy.filter).unwrap());
        }
    }

    #[test]
    fn global_filter_mapping() {
        assert_eq!(global_filter(&GlobalFilterConfig::Off).unwrap(), None);
        assert_eq!(
            global_filter(&GlobalFilterConfig::Allow(vec!["example.com".into()])).unwrap(),
            Some(HostFilter::Allow(vec![FilterRule::from_str("example.com").unwrap()]))
        );
        assert_eq!(
            global_filter(&GlobalFilterConfig::Block(vec!["ads.example".into()])).unwrap(),
            Some(HostFilter::Block(vec![FilterRule::from_str("ads.example").unwrap()]))
        );
        assert!(matches!(
            global_filter(&GlobalFilterConfig::Block(vec!["".into()])),
            Err(MappingError::InvalidFilterRule { scope: "filter", .. })
        ));
    }

    #[test]
    fn tunnel_maps_forward_off_with_filter_always_compiled_and_mitm_inactive() {
        let mut tunnel = Tunnel {
            name: "t".into(),
            hops: vec![hop()],
            mitm: Some(MitmConfig {
                cert_ttl: Duration::from_secs(600),
                cert_cache_max_entries: 42,
                ..MitmConfig::default()
            }),
            socks_block_web: true,
            ..Tunnel::default()
        };
        tunnel.forward.enabled = false;
        tunnel.forward.allow = vec!["allowed.example".into()];
        tunnel.forward.block = vec!["*.example".into()];

        let filter = tunnel_forward_filter(&tunnel).unwrap();
        assert!(filter.is_some());

        let cfg = tunnel_to_engine_config(&tunnel).unwrap();
        assert!(!cfg.forward_enabled);
        assert_eq!((cfg.forward_server.http_port, cfg.forward_server.socks_port), (0, 0));
        assert_eq!(cfg.forward_filter, filter);
        assert!(!cfg.mitm_enabled);
        assert!(cfg.socks_block_web);
    }

    #[test]
    fn tunnel_maps_forward_on_with_mitm_and_filter() {
        let mut tunnel = Tunnel {
            name: "t".into(),
            hops: vec![hop()],
            mitm: Some(MitmConfig {
                cert_ttl: Duration::from_secs(600),
                cert_cache_max_entries: 42,
                ..MitmConfig::default()
            }),
            socks_block_web: true,
            ..Tunnel::default()
        };
        tunnel.forward.enabled = true;
        tunnel.forward.bind = IpAddr::V4(Ipv4Addr::LOCALHOST);
        tunnel.forward.http_port = 8128;
        tunnel.forward.socks_port = 1180;
        tunnel.forward.max_connections = 512;
        tunnel.forward.block = vec!["ads.example".into()];

        let cfg = tunnel_to_engine_config(&tunnel).unwrap();
        assert!(cfg.forward_enabled);
        assert_eq!(cfg.forward_server.http_port, 8128);
        assert_eq!(cfg.forward_server.socks_port, 1180);
        assert_eq!(cfg.forward_server.max_connections, 512);
        assert_eq!(cfg.reverse_max_connections, 512);
        assert_eq!(
            cfg.forward_filter,
            Some(HostFilter::Block(vec![FilterRule::from_str("ads.example").unwrap()]))
        );
        assert!(cfg.mitm_enabled);
        assert_eq!(cfg.mitm_options.cert_ttl, Duration::from_secs(600));
        assert_eq!(cfg.mitm_options.cert_cache_max, 42);
        assert!(cfg.socks_block_web);
    }

    #[test]
    fn proxy_compiles_synthetic_tunnel_and_forward_targets_without_manual_profiles() {
        use crate::v2_model::{forward_target_name, tunnel_target_name};
        use rusty_conduit_engine::router::Router;

        let t1 = TunnelId::new();
        let t2 = TunnelId::new();
        let f1 = Uuid::new_v4();
        let t1_wire = tunnel_target_name(t1);
        let f1_wire = forward_target_name(t2, f1);

        let mut rule = rule_to_target(RouteOneOrMany::Many(vec![
            f1_wire.clone(),
            "direct".into(),
        ]));
        rule.host_wildcard = Some(RouteOneOrMany::One("*.corp.example".into()));

        let mut proxy = Proxy {
            name: "p".into(),
            profiles: Vec::new(),
            routing: RoutingTablesConfig {
                default: RouteOneOrMany::One(t1_wire.clone()),
                resolve_dns: false,
                rules: vec![rule],
                http: Some(RoutingTable {
                    default: Some(RouteOneOrMany::One(f1_wire.clone())),
                    inherit: true,
                    rules: Vec::new(),
                }),
                socks: None,
            },
            ..Proxy::default()
        };

        assert_eq!(proxy_referenced_tunnels(&proxy), vec![t1, t2]);
        assert_eq!(proxy_referenced_forwards(&proxy), vec![(t2, f1)]);
        assert_eq!(
            proxy_referenced_targets(&proxy),
            vec![
                TargetRef::Tunnel(t1),
                TargetRef::TunnelForward { tunnel_id: t2, forward_id: f1 },
                TargetRef::Direct,
            ]
        );

        let input = proxy_to_routing_input(&proxy, &BTreeMap::new(), &[]).unwrap();
        assert_eq!(input.profiles[&t1_wire].kind, ProfileType::External);
        assert_eq!(input.profiles[&f1_wire].kind, ProfileType::External);
        input.validate().unwrap();
        Router::from_input(&input).unwrap();

        // Also ensure no duplicate entries if referenced again.
        proxy.routing.socks = Some(RoutingTable {
            default: Some(RouteOneOrMany::One(t1_wire)),
            inherit: false,
            rules: Vec::new(),
        });
        assert_eq!(proxy_referenced_tunnels(&proxy), vec![t1, t2]);
    }

    #[test]
    fn composite_slots_resolve_to_tunnel_forwards_and_tunnels() {
        use crate::v2_model::{forward_target_name, tunnel_target_name};
        use rusty_conduit_engine::router::{RouteRequest, Router};
        use rusty_conduit_engine::routing::Inbound;

        let (forwards_tunnel, other_tunnel) = (TunnelId::new(), TunnelId::new());
        let (http_fwd, socks_fwd) = (Uuid::new_v4(), Uuid::new_v4());
        let http_wire = forward_target_name(forwards_tunnel, http_fwd);
        let socks_wire = forward_target_name(forwards_tunnel, socks_fwd);
        let tunnel_wire = tunnel_target_name(other_tunnel);

        let mut composite = upstream(
            "vpn",
            UpstreamKind::Composite {
                http: http_wire.clone(),
                https: tunnel_wire.clone(),
                fallback: socks_wire.clone(),
            },
        );
        (composite.host, composite.port, composite.username) = (None, None, None);
        let mut proxy = Proxy { name: "p".into(), profiles: vec![composite], ..Proxy::default() };
        proxy.routing.default = RouteOneOrMany::One("vpn".into());

        assert_eq!(proxy_referenced_tunnels(&proxy), vec![forwards_tunnel, other_tunnel]);
        assert_eq!(
            proxy_referenced_forwards(&proxy),
            vec![(forwards_tunnel, http_fwd), (forwards_tunnel, socks_fwd)]
        );

        let input = proxy_to_routing_input(&proxy, &BTreeMap::new(), &[]).unwrap();
        for wire in [&http_wire, &socks_wire, &tunnel_wire] {
            assert_eq!(input.profiles[wire].kind, ProfileType::External, "{wire}");
        }
        input.validate().unwrap();
        let router = Router::from_input(&input).unwrap();

        let resolved = |inbound: Inbound, scheme: Option<&str>| {
            let req = RouteRequest { inbound, host: "example.com", port: 443, scheme, url: None };
            router.route(&req).unwrap().targets[0].profile.clone()
        };
        assert_eq!(resolved(Inbound::Http, Some("http")), http_wire);
        assert_eq!(resolved(Inbound::Http, Some("https")), tunnel_wire);
        assert_eq!(resolved(Inbound::Socks, None), socks_wire);
    }
}
