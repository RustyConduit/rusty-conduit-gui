//! Session-editor helpers: port-conflict detection, the filter tester, and the OpenSSH check.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::net::{IpAddr, TcpListener};
use std::str::FromStr;

use conduit_core::{
    block_list, proxy_blocklist_policy, BlockListGroup, ForwardDirection, GlobalFilterConfig, Proxy,
    ProxyId, TunnelId,
};
use conduit_openssh::OpenSshBinaryInfo;
use rusty_conduit_engine::filter::{private_network_rules, FilterRule, HostFilter};
use serde::{Deserialize, Serialize};

use super::{AppController, AppError};

/// `kind` of a conflict with another saved Proxy's listener.
const CONFLICT_PROXY: &str = "proxy";
/// `kind` of a conflict with a Tunnel's local port forward.
const CONFLICT_TUNNEL: &str = "tunnel";
/// `kind` of a conflict with a socket already bound on this machine.
const CONFLICT_OS_SOCKET: &str = "os_socket";
/// The program used when a session does not name one.
const DEFAULT_SSH_BIN: &str = "ssh";

/// One reason a port cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PortConflict {
    pub port: u16,
    /// `session` | `proxy` | `tunnel` | `os_socket`.
    pub kind: &'static str,
    pub detail: String,
}

/// Every conflict found for the requested ports.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PortConflictReport {
    pub conflicts: Vec<PortConflict>,
}

/// Whether the tested rules form an allowlist, a blocklist, or a blocklist with allowlist exceptions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterMode {
    Allow,
    Block,
    BlockExcept,
}

/// A rule that failed to parse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RuleError {
    pub index: usize,
    pub rule: String,
    pub message: String,
}

/// Outcome of testing a destination against a rule list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilterTestResult {
    /// Every rule parsed and the target is non-empty.
    pub valid: bool,
    /// `None` when the input is not valid.
    pub allowed: Option<bool>,
    pub reason: String,
    pub rule_errors: Vec<RuleError>,
}

/// Checks the configured `ssh` program. A missing or blank value means the default, `ssh`.
pub fn check_openssh_binary(ssh_bin: Option<String>) -> OpenSshBinaryInfo {
    let requested = ssh_bin
        .as_deref()
        .map(str::trim)
        .filter(|bin| !bin.is_empty())
        .unwrap_or(DEFAULT_SSH_BIN);
    conduit_openssh::check_openssh_binary(requested)
}

/// Two binds collide on the same IP, or when either listens on all interfaces.
fn binds_overlap(a: IpAddr, b: IpAddr) -> bool {
    a == b || a.is_unspecified() || b.is_unspecified()
}

/// `true` when one of the exceptions covers `target`.
fn is_exception(allow: &[FilterRule], target: &str) -> bool {
    HostFilter::from_lists(allow.to_vec(), Vec::new())
        .is_some_and(|filter| filter.check_host(target).is_ok())
}

/// Tests `target` the way the engine does: an empty rule list means no filter is active.
///
/// For [`FilterMode::BlockExcept`], `rules` are the blocklist rules and `allow_rules` are the
/// allowlist exceptions. Exceptions alone never deny anything. `block_private` adds the private
/// networks as `conduit_core::proxy_filter` does: as block rules, with the allow rules of any
/// mode as their exceptions.
pub fn test_filter_rules(
    mode: FilterMode,
    rules: &[String],
    allow_rules: Option<&[String]>,
    block_private: bool,
    target: &str,
) -> FilterTestResult {
    let mut parsed = Vec::with_capacity(rules.len());
    let mut rule_errors = Vec::new();
    for (index, rule) in rules.iter().enumerate() {
        match FilterRule::from_str(rule) {
            Ok(rule) => parsed.push(rule),
            Err(message) => rule_errors.push(RuleError { index, rule: rule.clone(), message }),
        }
    }
    let mut parsed_allow = Vec::new();
    if let Some(extra) = allow_rules {
        for (offset, rule) in extra.iter().enumerate() {
            match FilterRule::from_str(rule) {
                Ok(rule) => parsed_allow.push(rule),
                Err(message) => rule_errors.push(RuleError {
                    index: rules.len() + offset,
                    rule: rule.clone(),
                    message,
                }),
            }
        }
    }
    let invalid = |reason: String, rule_errors| FilterTestResult {
        valid: false,
        allowed: None,
        reason,
        rule_errors,
    };
    if !rule_errors.is_empty() {
        let reason = format!("{} rule(s) could not be parsed", rule_errors.len());
        return invalid(reason, rule_errors);
    }
    let target = target.trim();
    if target.is_empty() {
        return invalid("enter an IP address or domain to test".into(), rule_errors);
    }
    let filter = match mode {
        _ if block_private => {
            let (allow, mut block) = match mode {
                FilterMode::Allow => (parsed, Vec::new()),
                FilterMode::Block => (Vec::new(), parsed),
                FilterMode::BlockExcept => (parsed_allow.clone(), parsed),
            };
            block.extend(private_network_rules());
            HostFilter::from_lists(allow, block)
        }
        FilterMode::Allow => HostFilter::from_lists(parsed, Vec::new()),
        FilterMode::Block => HostFilter::from_lists(Vec::new(), parsed),
        FilterMode::BlockExcept => {
            HostFilter::from_lists_with_blocklists(parsed_allow.clone(), parsed)
        }
    };
    let Some(filter) = filter else {
        let reason = if parsed_allow.is_empty() || mode != FilterMode::BlockExcept {
            "no rules are set, so every destination is allowed".into()
        } else if is_exception(&parsed_allow, target) {
            format!("destination {target} is allowed by an allowlist exception")
        } else {
            format!("destination {target} is not in the blocklist")
        };
        return FilterTestResult {
            valid: true,
            allowed: Some(true),
            reason,
            rule_errors,
        };
    };
    let (allowed, reason) = match filter.check_host(target) {
        Ok(()) => {
            let reason = match &filter {
                HostFilter::Allow(_) => format!("destination {target} is in the allowlist"),
                HostFilter::Block(_) => format!("destination {target} is not in the blocklist"),
                HostFilter::BlockExcept { .. } => {
                    if is_exception(filter.allow_rules(), target) {
                        format!("destination {target} is allowed by an allowlist exception")
                    } else {
                        format!("destination {target} is not in the blocklist")
                    }
                }
                _ => format!("destination {target} is allowed"),
            };
            (true, reason)
        }
        Err(denied) => (false, denied.0),
    };
    FilterTestResult { valid: true, allowed: Some(allowed), reason, rule_errors }
}

/// How a list is named in a test result. HaGeZi's own titles, such as "Normal", say too little.
fn block_list_name(id: &str) -> String {
    match block_list(id) {
        Some(list) if list.group == BlockListGroup::Other => list.title.to_string(),
        Some(list) => format!("HaGeZi {}", list.title),
        None => id.to_string(),
    }
}

impl AppController {
    /// Filter tester: [`test_filter_rules`], then the chosen blocklists, as a Proxy checks them.
    /// A list that no saved Proxy uses is not downloaded yet; the reason then says so.
    pub fn test_filter(
        &self,
        mode: FilterMode,
        rules: &[String],
        allow_rules: Option<&[String]>,
        block_lists: &[String],
        block_private: bool,
        target: &str,
    ) -> Result<FilterTestResult, AppError> {
        let mut result = test_filter_rules(mode, rules, allow_rules, block_private, target);
        if block_lists.is_empty() || result.allowed != Some(true) {
            return Ok(result);
        }
        let target = target.trim();
        let allow = match mode {
            FilterMode::BlockExcept => allow_rules.unwrap_or_default().to_vec(),
            FilterMode::Allow | FilterMode::Block => Vec::new(),
        };
        let parsed: Vec<FilterRule> = allow.iter().filter_map(|r| r.parse().ok()).collect();
        if is_exception(&parsed, target) {
            return Ok(result);
        }

        let store = self.block_list_store();
        let status = store.status();
        let mut missing = Vec::new();
        for id in block_lists {
            match status.iter().find(|list| list.id == *id) {
                Some(list) if list.names > 0 => {}
                Some(_) => missing.push(block_list_name(id)),
                None => return Err(AppError::Invalid(format!("unknown blocklist {id:?}"))),
            }
        }
        // The same policy that a saved Proxy gets.
        let proxy = Proxy {
            filter: GlobalFilterConfig::BlockExcept { block: Vec::new(), allow },
            block_lists: block_lists.to_vec(),
            ..Proxy::default()
        };
        let policy = proxy_blocklist_policy(&proxy, store.lists())
            .map_err(|e| AppError::Invalid(e.to_string()))?;
        let blocked_by: Vec<String> = policy
            .iter()
            .flat_map(|policy| policy.blocked_by(target))
            .map(block_list_name)
            .collect();
        if !blocked_by.is_empty() {
            result.allowed = Some(false);
            result.reason = format!("destination {target} is blocked by {}", blocked_by.join(", "));
        } else if mode != FilterMode::Allow || rules.is_empty() {
            result.reason = format!("destination {target} is not in any blocklist");
        }
        if !missing.is_empty() {
            let missing = missing.join(", ");
            result.reason.push_str(&format!(" (not checked: {missing}, not downloaded yet)"));
        }
        Ok(result)
    }

    /// Checks each non-zero port of a Tunnel draft's forward proxy or local forward against
    /// other saved Tunnels and the live OS socket table. A listener Tunnel `tunnel_id` itself
    /// holds (saved or while running) is not a conflict.
    pub fn check_port_conflicts(
        &self,
        tunnel_id: Option<TunnelId>,
        bind: IpAddr,
        http_port: u16,
        socks_port: u16,
    ) -> PortConflictReport {
        let config = self.config_snapshot();
        // What this Tunnel holds now: its proxy listeners and its bound local forwards.
        let own_listeners: Vec<std::net::SocketAddr> = tunnel_id
            .and_then(|id| self.tunnels().snapshot(id).ok())
            .map(|snapshot| {
                let proxies = snapshot.listeners.into_iter().map(|l| l.addr);
                let forwards = snapshot
                    .port_forwards
                    .into_iter()
                    .filter(|f| f.direction == ForwardDirection::Local && f.error.is_none())
                    .map(|f| f.listen);
                proxies.chain(forwards).collect()
            })
            .unwrap_or_default();
        let owned = |port: u16, addr: &std::net::SocketAddr| addr.port() == port && binds_overlap(bind, addr.ip());
        let live_tunnel_forwards = self.tunnels().forward_listeners();
        let ports: BTreeSet<u16> = [http_port, socks_port].into_iter().filter(|p| *p != 0).collect();

        let mut conflicts = Vec::new();
        for port in ports {
            let mut reported_tunnel_forward = false;
            for tunnel in config.tunnels.iter().filter(|t| Some(t.id) != tunnel_id) {
                if binds_overlap(bind, tunnel.forward.bind) {
                    // A Tunnel whose forward proxy is switched off holds no forward ports.
                    let (tunnel_http, tunnel_socks) = tunnel.forward.effective_ports();
                    let roles = [("HTTP", tunnel_http), ("SOCKS", tunnel_socks)];
                    for (role, _) in roles.iter().filter(|(_, p)| *p == port) {
                        reported_tunnel_forward = true;
                        conflicts.push(PortConflict {
                            port,
                            kind: CONFLICT_TUNNEL,
                            detail: format!(
                                "tunnel \"{}\" uses {}:{port} for {role}",
                                tunnel.name, tunnel.forward.bind
                            ),
                        });
                    }
                }
                let forwards = tunnel
                    .active_forwards_in(ForwardDirection::Local)
                    .filter(|f| f.port == port && binds_overlap(bind, f.bind));
                for forward in forwards {
                    reported_tunnel_forward = true;
                    conflicts.push(PortConflict {
                        port,
                        kind: CONFLICT_TUNNEL,
                        detail: format!(
                            "tunnel \"{}\" forwards {} to {}",
                            tunnel.name,
                            forward.listen(),
                            forward.destination()
                        ),
                    });
                }
            }
            if !reported_tunnel_forward {
                for addr in live_tunnel_forwards.iter().filter(|addr| {
                    owned(port, addr) && !own_listeners.iter().any(|own| own == *addr)
                }) {
                    conflicts.push(PortConflict {
                        port,
                        kind: CONFLICT_TUNNEL,
                        detail: format!("a running tunnel forward listener uses {addr}"),
                    });
                }
            }
            if own_listeners.iter().any(|addr| owned(port, addr)) {
                continue;
            }
            if let Err(error) = TcpListener::bind((bind, port)) {
                if error.kind() == ErrorKind::AddrInUse {
                    conflicts.push(PortConflict {
                        port,
                        kind: CONFLICT_OS_SOCKET,
                        detail: format!("{bind}:{port} is already in use on this machine"),
                    });
                }
            }
        }
        PortConflictReport { conflicts }
    }

    /// Checks each non-zero port of a Proxy draft against other saved Proxies, every Tunnel's
    /// local port forwards, and the live OS socket table. A listener `proxy_id` itself holds
    /// while running is not a conflict.
    pub fn check_proxy_port_conflicts(
        &self,
        proxy_id: Option<ProxyId>,
        bind: IpAddr,
        http_port: u16,
        socks_port: u16,
    ) -> PortConflictReport {
        let config = self.config_snapshot();
        let own_listeners: Vec<std::net::SocketAddr> = proxy_id
            .and_then(|id| self.proxies().snapshot(id).ok())
            .map(|snapshot| snapshot.listeners.into_iter().map(|l| l.addr).collect())
            .unwrap_or_default();
        let live_tunnel_forwards = self.tunnels().forward_listeners();
        let ports: BTreeSet<u16> = [http_port, socks_port].into_iter().filter(|p| *p != 0).collect();

        let mut conflicts = Vec::new();
        for port in ports {
            for other in config.proxies.iter().filter(|p| Some(p.id) != proxy_id) {
                if !binds_overlap(bind, other.listeners.bind) {
                    continue;
                }
                let roles = [("HTTP", other.listeners.http_port), ("SOCKS", other.listeners.socks_port)];
                for (role, _) in roles.iter().filter(|(_, p)| *p == port) {
                    conflicts.push(PortConflict {
                        port,
                        kind: CONFLICT_PROXY,
                        detail: format!(
                            "proxy \"{}\" uses {}:{port} for {role}",
                            other.name, other.listeners.bind
                        ),
                    });
                }
            }
            let mut reported_tunnel_forward = false;
            for tunnel in &config.tunnels {
                if binds_overlap(bind, tunnel.forward.bind) {
                    let (tunnel_http, tunnel_socks) = tunnel.forward.effective_ports();
                    let roles = [("HTTP", tunnel_http), ("SOCKS", tunnel_socks)];
                    for (role, _) in roles.iter().filter(|(_, p)| *p == port) {
                        reported_tunnel_forward = true;
                        conflicts.push(PortConflict {
                            port,
                            kind: CONFLICT_TUNNEL,
                            detail: format!(
                                "tunnel \"{}\" uses {}:{port} for {role}",
                                tunnel.name, tunnel.forward.bind
                            ),
                        });
                    }
                }
                let forwards = tunnel
                    .active_forwards_in(ForwardDirection::Local)
                    .filter(|f| f.port == port && binds_overlap(bind, f.bind));
                for forward in forwards {
                    conflicts.push(PortConflict {
                        port,
                        kind: CONFLICT_TUNNEL,
                        detail: format!(
                            "tunnel \"{}\" forwards {} to {}",
                            tunnel.name,
                            forward.listen(),
                            forward.destination()
                        ),
                    });
                }
            }
            if !reported_tunnel_forward {
                for addr in live_tunnel_forwards
                    .iter()
                    .filter(|addr| addr.port() == port && binds_overlap(bind, addr.ip()))
                {
                    conflicts.push(PortConflict {
                        port,
                        kind: CONFLICT_TUNNEL,
                        detail: format!("a running tunnel forward listener uses {addr}"),
                    });
                }
            }
            let owned = own_listeners
                .iter()
                .any(|addr| addr.port() == port && binds_overlap(bind, addr.ip()));
            if owned {
                continue;
            }
            if let Err(error) = TcpListener::bind((bind, port)) {
                if error.kind() == ErrorKind::AddrInUse {
                    conflicts.push(PortConflict {
                        port,
                        kind: CONFLICT_OS_SOCKET,
                        detail: format!("{bind}:{port} is already in use on this machine"),
                    });
                }
            }
        }
        PortConflictReport { conflicts }
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_support::*;
    use super::super::tunnels::tests::tunnel;
    use super::*;
    use uuid::Uuid;

    fn rules(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn add_tunnel(c: &AppController, name: &str, bind: &str, http: u16, socks: u16) -> TunnelId {
        let mut t = tunnel(name, 22);
        t.forward.enabled = true;
        t.forward.bind = bind.parse().unwrap();
        t.forward.http_port = http;
        t.forward.socks_port = socks;
        c.upsert_tunnel(t).unwrap().id
    }

    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    const LOOPBACK: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    #[tokio::test]
    async fn parity_port_conflict_with_other_tunnel_respects_bind_overlap() {
        let dir = TempDir::new();
        let c = controller(&dir);
        let port = free_port();
        add_tunnel(&c, "same", "127.0.0.1", port, 0);
        add_tunnel(&c, "wildcard", "0.0.0.0", 0, port);
        add_tunnel(&c, "elsewhere", "127.0.0.2", port, 0);

        let report = c.check_port_conflicts(None, LOOPBACK, port, 0);
        let details: Vec<&str> = report.conflicts.iter().map(|x| x.detail.as_str()).collect();
        assert_eq!(report.conflicts.len(), 2, "{details:?}");
        assert!(report.conflicts.iter().all(|x| x.kind == "tunnel" && x.port == port));
        assert!(details.iter().any(|d| d.contains("\"same\"") && d.contains("HTTP")));
        assert!(details.iter().any(|d| d.contains("\"wildcard\"") && d.contains("SOCKS")));
    }

    #[tokio::test]
    async fn parity_port_check_ignores_the_edited_tunnel_and_zero_ports() {
        let dir = TempDir::new();
        let c = controller(&dir);
        let port = free_port();
        let id = add_tunnel(&c, "self", "127.0.0.1", port, 0);
        assert!(c.check_port_conflicts(Some(id), LOOPBACK, port, 0).conflicts.is_empty());
        assert!(c.check_port_conflicts(None, LOOPBACK, 0, 0).conflicts.is_empty());
    }

    #[tokio::test]
    async fn parity_port_check_sees_other_tunnels_local_forwards() {
        let dir = TempDir::new();
        let c = controller(&dir);
        let port = free_port();
        let mut t = tunnel("db", 22);
        t.port_forwards = vec![conduit_core::PortForward {
            id: Uuid::new_v4(),
            port,
            dest_host: "db.internal".into(),
            dest_port: 5432,
            ..Default::default()
        }];
        let mut remote = t.port_forwards[0].clone();
        remote.id = Uuid::new_v4();
        remote.direction = ForwardDirection::Remote;
        remote.port = free_port();
        t.port_forwards.push(remote.clone());
        let id = c.upsert_tunnel(t).unwrap().id;

        let report = c.check_port_conflicts(None, LOOPBACK, port, 0);
        assert_eq!(report.conflicts.len(), 1, "{report:?}");
        assert!(report.conflicts[0].detail.contains("forwards 127.0.0.1"));
        // A remote forward listens on the target, not here.
        assert!(c.check_port_conflicts(None, LOOPBACK, remote.port, 0).conflicts.is_empty());
        // The Tunnel's own forwards are not a conflict.
        assert!(c.check_port_conflicts(Some(id), LOOPBACK, port, 0).conflicts.is_empty());
    }

    #[tokio::test]
    async fn parity_port_check_ignores_a_tunnel_with_forward_switched_off() {
        let dir = TempDir::new();
        let c = controller(&dir);
        let port = free_port();
        let mut off = tunnel("off", 22);
        off.forward.http_port = port;
        off.forward.enabled = false;
        off.reverse.enabled = true;
        off.reverse.reverse_http_port = 8888;
        c.upsert_tunnel(off).unwrap();
        assert!(c.check_port_conflicts(None, LOOPBACK, port, 0).conflicts.is_empty());
    }

    #[tokio::test]
    async fn parity_port_check_reports_a_busy_os_socket_once() {
        let dir = TempDir::new();
        let c = controller(&dir);
        let held = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = held.local_addr().unwrap().port();
        let report = c.check_port_conflicts(None, LOOPBACK, port, port);
        assert_eq!(report.conflicts.len(), 1);
        assert_eq!(report.conflicts[0].kind, "os_socket");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn parity_running_tunnel_does_not_conflict_with_its_own_listener() {
        let dir = TempDir::new();
        let c = unlocked(&dir).await;
        let node = spawn_node().await;
        let secret = c
            .set_password_secret(None, crate::controller::SecretInput::new(SERVER_PASSWORD))
            .unwrap();
        let port = free_port();
        let mut t = tunnel("own", node.port);
        t.forward.enabled = true;
        t.forward.http_port = port;
        t.forward.socks_port = 0;
        t.hops[0].host.auth = vec![conduit_core::AuthMethod::Password { secret: secret.secret_ref }];
        let id = c.upsert_tunnel(t).unwrap().id;
        c.start_tunnel(id).await.unwrap();
        let prompt = wait_for_tunnel_prompt(&c, id).await;
        c.approve_tunnel_host_key(id, &prompt.sha256).unwrap();
        wait_for_tunnel_state(&c, id, conduit_runtime::SessionState::Connected).await;

        assert!(c.check_port_conflicts(Some(id), LOOPBACK, port, 0).conflicts.is_empty());
        let other = c.check_port_conflicts(None, LOOPBACK, port, 0);
        assert!(other.conflicts.iter().any(|x| x.kind == "tunnel"));
        assert!(other.conflicts.iter().any(|x| x.kind == "os_socket"));
        c.stop_tunnel(id).await.unwrap();
    }

    #[test]
    fn parity_filter_allow_and_block_modes() {
        let list = rules(&["10.0.0.0/8", "*.example.com"]);
        let check = |mode, target| test_filter_rules(mode, &list, None, false, target).allowed;
        assert_eq!(check(FilterMode::Allow, "10.1.2.3"), Some(true));
        assert_eq!(check(FilterMode::Allow, "api.example.com"), Some(true));
        assert_eq!(check(FilterMode::Allow, "example.com"), Some(false));
        assert_eq!(check(FilterMode::Block, "10.1.2.3"), Some(false));
        assert_eq!(check(FilterMode::Block, "8.8.8.8"), Some(true));

        let block = rules(&["*.domain.net"]);
        let allow = rules(&["test.domain.net"]);
        assert_eq!(
            test_filter_rules(FilterMode::BlockExcept, &block, Some(&allow), false, "test.domain.net").allowed,
            Some(true)
        );
        assert_eq!(
            test_filter_rules(FilterMode::BlockExcept, &block, Some(&allow), false, "other.domain.net").allowed,
            Some(false)
        );
        assert_eq!(
            test_filter_rules(FilterMode::BlockExcept, &block, Some(&allow), false, "example.org").allowed,
            Some(true)
        );
    }

    #[test]
    fn parity_filter_exceptions_without_block_rules_deny_nothing() {
        let allow = rules(&["ok.example"]);
        let check = |target| test_filter_rules(FilterMode::BlockExcept, &[], Some(&allow), false, target);
        let other = check("other.example");
        assert_eq!(other.allowed, Some(true));
        assert_eq!(other.reason, "destination other.example is not in the blocklist");
        let excepted = check("ok.example");
        assert_eq!(excepted.allowed, Some(true));
        assert_eq!(excepted.reason, "destination ok.example is allowed by an allowlist exception");
    }

    #[tokio::test]
    async fn parity_filter_checks_the_chosen_block_lists_like_a_proxy() {
        let dir = TempDir::new();
        let c = controller(&dir);
        let mut saved = v2_proxy("p", "127.0.0.1", 1, 0);
        saved.block_lists = vec!["hagezi-normal".into(), "stevenblack".into()];
        c.upsert_proxy(saved).await.unwrap();
        c.refresh_block_lists().await.unwrap();

        let test = |mode, own: &[&str], allow: &[&str], lists: &[&str], target: &str| {
            let result =
                c.test_filter(mode, &rules(own), Some(&rules(allow)), &rules(lists), false, target).unwrap();
            (result.allowed.unwrap(), result.reason)
        };
        let (block, except) = (FilterMode::Block, FilterMode::BlockExcept);
        let answer = |allowed: bool, reason: &str| (allowed, reason.to_string());

        assert_eq!(
            test(block, &[], &[], &["hagezi-normal"], LISTED_HOST),
            answer(false, "destination ads.example is blocked by HaGeZi Normal")
        );
        assert_eq!(
            test(block, &[], &[], &["hagezi-normal", "stevenblack"], " ads.example "),
            answer(false, "destination ads.example is blocked by HaGeZi Normal, Steven Black")
        );
        assert_eq!(
            test(block, &["x.example"], &[], &["hagezi-normal"], "news.example"),
            answer(true, "destination news.example is not in any blocklist")
        );
        // The user's own rules come first, and an exception wins over a list.
        assert_eq!(
            test(block, &[LISTED_HOST], &[], &["hagezi-normal"], LISTED_HOST),
            answer(false, "destination ads.example is blocklisted")
        );
        assert_eq!(
            test(except, &[], &[LISTED_HOST], &["hagezi-normal", "hagezi-tif"], LISTED_HOST),
            answer(true, "destination ads.example is allowed by an allowlist exception")
        );
        // A list that is not downloaded yet is named, whatever the other lists say.
        assert_eq!(
            test(block, &[], &[], &["hagezi-tif", "adguard-dns"], LISTED_HOST),
            answer(
                true,
                "destination ads.example is not in any blocklist (not checked: HaGeZi Threat \
                 Intelligence Feeds, AdGuard DNS filter, not downloaded yet)"
            )
        );
        assert_eq!(
            test(block, &[], &[], &["hagezi-normal", "hagezi-tif"], LISTED_HOST),
            answer(
                false,
                "destination ads.example is blocked by HaGeZi Normal (not checked: HaGeZi Threat \
                 Intelligence Feeds, not downloaded yet)"
            )
        );
        // Without lists, nothing changes.
        assert_eq!(
            test(block, &[], &[], &[], LISTED_HOST),
            answer(true, "no rules are set, so every destination is allowed")
        );
        assert!(matches!(
            c.test_filter(block, &[], None, &rules(&["nope"]), false, LISTED_HOST),
            Err(AppError::Invalid(_))
        ));
    }

    #[test]
    fn parity_filter_block_private_matches_the_saved_proxy() {
        let (own, allow) = (rules(&["10.1.2.3", "a.example"]), rules(&["10.1.2.3"]));
        for (mode, filter) in [
            (FilterMode::Allow, GlobalFilterConfig::Allow(own.clone())),
            (FilterMode::Block, GlobalFilterConfig::Block(own.clone())),
            (
                FilterMode::BlockExcept,
                GlobalFilterConfig::BlockExcept { block: own.clone(), allow: allow.clone() },
            ),
        ] {
            let proxy = Proxy { filter, block_private_networks: true, ..Proxy::default() };
            let saved = conduit_core::proxy_filter(&proxy).unwrap().unwrap();
            for target in ["10.1.2.3", "10.9.9.9", "192.168.1.1", "a.example", "8.8.8.8"] {
                let tested = test_filter_rules(mode, &own, Some(&allow), true, target);
                assert_eq!(tested.allowed, Some(saved.check_host(target).is_ok()), "{mode:?} {target}");
            }
        }
        let off = |block_private| test_filter_rules(FilterMode::Block, &[], None, block_private, "10.0.0.1");
        assert_eq!((off(false).allowed, off(true).allowed), (Some(true), Some(false)));
    }

    #[test]
    fn parity_filter_reports_every_bad_rule_with_its_index() {
        let result = test_filter_rules(FilterMode::Allow, &rules(&["ok.example", "10.0.0.0/99", "a*b"]), None, false, "x");
        assert!(!result.valid);
        assert_eq!(result.allowed, None);
        let indexes: Vec<usize> = result.rule_errors.iter().map(|e| e.index).collect();
        assert_eq!(indexes, [1, 2]);
    }

    #[test]
    fn parity_filter_empty_rules_and_empty_target() {
        let none = test_filter_rules(FilterMode::Allow, &[], None, false, "anything.example");
        assert!(none.valid);
        assert_eq!(none.allowed, Some(true));
        let blank = test_filter_rules(FilterMode::Block, &rules(&["a.example"]), None, false, "  ");
        assert!(!blank.valid);
        assert_eq!(blank.allowed, None);
    }

    fn v2_proxy(name: &str, bind: &str, http: u16, socks: u16) -> conduit_core::Proxy {
        conduit_core::Proxy {
            id: ProxyId::new(),
            name: name.into(),
            listeners: conduit_core::ListenerConfig {
                bind: bind.parse().unwrap(),
                http_port: http,
                socks_port: socks,
                ..conduit_core::ListenerConfig::default()
            },
            ..conduit_core::Proxy::default()
        }
    }

    #[tokio::test]
    async fn parity_proxy_port_check_sees_proxies_tunnel_forwards_and_os_sockets() {
        let dir = TempDir::new();
        let c = controller(&dir);
        let other = v2_proxy("other", "0.0.0.0", 18080, 18081);
        let own = v2_proxy("own", "127.0.0.1", 18082, 0);
        let mut tunnel = conduit_core::Tunnel { name: "fwd".into(), ..conduit_core::Tunnel::default() };
        tunnel.port_forwards.push(conduit_core::PortForward {
            enabled: true,
            direction: ForwardDirection::Local,
            bind: "127.0.0.1".parse().unwrap(),
            port: 18083,
            dest_host: "db".into(),
            dest_port: 5432,
            ..conduit_core::PortForward::default()
        });
        c.mutate_config(|config| {
            config.proxies.extend([other.clone(), own.clone()]);
            config.tunnels.push(tunnel);
            Ok(())
        })
        .unwrap();
        let loopback: IpAddr = "127.0.0.1".parse().unwrap();

        let report = c.check_proxy_port_conflicts(Some(own.id), loopback, 18080, 18083);
        let kinds: Vec<_> = report.conflicts.iter().map(|c| (c.port, c.kind)).collect();
        assert!(kinds.contains(&(18080, "proxy")), "{report:?}");
        assert!(kinds.contains(&(18083, "tunnel")), "{report:?}");

        // The edited Proxy's own saved ports are not conflicts.
        assert!(c.check_proxy_port_conflicts(Some(own.id), loopback, 18082, 0).conflicts.is_empty());
        // Without an id, the saved "own" Proxy conflicts like any other.
        assert_eq!(c.check_proxy_port_conflicts(None, loopback, 18082, 0).conflicts[0].kind, "proxy");

        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = held.local_addr().unwrap().port();
        let busy = c.check_proxy_port_conflicts(None, loopback, port, port);
        assert_eq!(busy.conflicts.len(), 1);
        assert_eq!(busy.conflicts[0].kind, "os_socket");
    }

    #[tokio::test]
    async fn parity_port_checks_see_saved_tunnel_forward_listeners() {
        let dir = TempDir::new();
        let c = controller(&dir);
        let http_port = free_port();
        let socks_port = free_port();
        let mut tunnel = conduit_core::Tunnel { name: "bastion".into(), ..conduit_core::Tunnel::default() };
        tunnel.forward.enabled = true;
        tunnel.forward.bind = LOOPBACK;
        tunnel.forward.http_port = http_port;
        tunnel.forward.socks_port = socks_port;
        c.mutate_config(|config| {
            config.tunnels.push(tunnel);
            Ok(())
        })
        .unwrap();

        let session_report = c.check_port_conflicts(None, LOOPBACK, http_port, socks_port);
        assert!(session_report.conflicts.iter().any(|x| x.port == http_port && x.kind == "tunnel"));
        assert!(session_report.conflicts.iter().any(|x| x.port == socks_port && x.kind == "tunnel"));

        let proxy_report = c.check_proxy_port_conflicts(None, LOOPBACK, http_port, socks_port);
        assert!(proxy_report.conflicts.iter().any(|x| x.port == http_port && x.kind == "tunnel"));
        assert!(proxy_report.conflicts.iter().any(|x| x.port == socks_port && x.kind == "tunnel"));
    }
}
