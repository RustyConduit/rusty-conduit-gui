//! Headless tests of Proxies that enforce shared blocklists and remember recent hosts: real requests through running
//! Proxies on loopback. An upstream HTTP proxy answers every request itself, so the tested host
//! names are never resolved.

#[allow(dead_code)]
#[path = "../../conduit-ssh/tests/common/mod.rs"]
mod common;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use common::{http_get, spawn_origin};
use conduit_core::{
    block_list_ids, GlobalFilterConfig, KnownHostsStore, Proxy, ProxyId, RouteInbound,
    RouteOneOrMany, UpstreamKind, UpstreamProfile,
};
use conduit_runtime::{ManagerConfig, ProxyManager, TunnelManager};
use conduit_vault::{Argon2Params, Vault};
use rusty_conduit_engine::blocklist::Blocklists;
use tokio::net::TcpListener;
use uuid::Uuid;

const LIST: &str = "hagezi-pro";
const LISTED: &str = "ads.example";
const UNLISTED: &str = "news.example";
const UPSTREAM: &str = "upstream";

struct Fixture {
    app_data: PathBuf,
    lists: Arc<Blocklists>,
    proxies: ProxyManager,
    upstream_port: u16,
}

impl Fixture {
    async fn new() -> Self {
        let app_data = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("conduit-blocklists-app-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&app_data).unwrap();
        let params =
            Argon2Params { memory_kib: 8 * 1024, time_cost: 1, parallelism: 1, derived_key_len: 32 };
        let vault = Vault::create_with_password(app_data.join("vault.bin"), b"pw", params).unwrap();
        let vault = Arc::new(RwLock::new(vault));
        let config = ManagerConfig::default();
        let tunnels = Arc::new(TunnelManager::new(
            Arc::clone(&vault),
            Arc::new(RwLock::new(KnownHostsStore::default())),
            config.clone(),
        ));
        let lists = Arc::new(Blocklists::new(block_list_ids()).unwrap());
        let proxies =
            ProxyManager::new(tunnels, vault, config).with_blocklists(Arc::clone(&lists));
        Self { app_data, lists, proxies, upstream_port: spawn_origin(b"served".to_vec()).await }
    }

    /// Replace the text of [`LIST`].
    fn fill(&self, text: &str) {
        let index = self.lists.names().iter().position(|name| name == LIST).unwrap();
        self.lists.update(vec![(index, Some(self.lists.parse(text)))]);
    }

    /// Save and start a Proxy that uses these lists.
    async fn start(&self, lists: &[&str], filter: GlobalFilterConfig) -> (Proxy, SocketAddr) {
        // Ports are given out by the system; a parallel test may take one before it is used.
        for _ in 0..10 {
            let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = probe.local_addr().unwrap().port();
            drop(probe);
            let mut proxy = Proxy {
                id: ProxyId::new(),
                name: format!("proxy-{port}"),
                filter: filter.clone(),
                block_lists: lists.iter().map(|id| id.to_string()).collect(),
                profiles: vec![UpstreamProfile {
                    name: UPSTREAM.into(),
                    kind: UpstreamKind::Http,
                    host: Some("127.0.0.1".into()),
                    port: Some(self.upstream_port),
                    username: None,
                    password: None,
                    bypass: Vec::new(),
                    color: None,
                }],
                ..Proxy::default()
            };
            proxy.listeners.http_port = port;
            proxy.listeners.socks_port = 0;
            proxy.routing.default = RouteOneOrMany::One(UPSTREAM.into());
            self.proxies.upsert_proxy(proxy.clone()).await.unwrap();
            match self.proxies.start(proxy.id).await {
                Ok(()) => {
                    let addr = self.proxies.snapshot(proxy.id).unwrap().listeners[0].addr;
                    return (proxy, addr);
                }
                Err(error) => {
                    eprintln!("port {port}: {error}");
                    self.proxies.remove_proxy(proxy.id).await.unwrap();
                }
            }
        }
        panic!("no Proxy could be started");
    }

    fn blocked(&self, id: ProxyId) -> Vec<String> {
        self.proxies.blocked_hosts(id).unwrap().into_iter().map(|entry| entry.host).collect()
    }

    /// Host, matched rule, and targets of every routed host, newest first.
    fn routed(&self, id: ProxyId) -> Vec<(String, Option<String>, String)> {
        let hosts = self.proxies.routed_hosts(id).unwrap();
        let view = |entry: conduit_runtime::RoutedHost| {
            (entry.host, entry.detail.rule, entry.detail.targets.join(","))
        };
        hosts.into_iter().map(view).collect()
    }

    async fn finish(self) {
        self.proxies.stop_all().await;
        let _ = std::fs::remove_dir_all(&self.app_data);
    }
}

async fn assert_blocked(proxy: SocketAddr, host: &str) {
    let (status, _) = http_get(proxy, host, 80).await;
    assert!(status.contains(" 403 "), "{host}: {status}");
}

async fn assert_served(proxy: SocketAddr, host: &str) {
    let (status, body) = http_get(proxy, host, 80).await;
    assert!(status.contains(" 200 "), "{host}: {status}");
    assert_eq!(body, b"served", "{host}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_listed_host_is_refused_only_where_the_list_is_used() {
    let f = Fixture::new().await;
    f.fill("ads.example\n");
    let (with_list, addr) = f.start(&[LIST], GlobalFilterConfig::Off).await;
    let (without, other_addr) = f.start(&[], GlobalFilterConfig::Off).await;

    assert_blocked(addr, LISTED).await;
    assert_served(addr, UNLISTED).await;
    assert_served(other_addr, LISTED).await;

    let blocked = f.proxies.blocked_hosts(with_list.id).unwrap();
    assert_eq!(blocked.len(), 1, "{blocked:?}");
    assert_eq!((blocked[0].host.as_str(), blocked[0].count), (LISTED, 1));
    assert_eq!(blocked[0].detail.lists, [LIST]);
    assert!(f.blocked(without.id).is_empty());

    f.proxies.clear_blocked_hosts(with_list.id).unwrap();
    assert!(f.blocked(with_list.id).is_empty());
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_exception_is_not_blocked() {
    let f = Fixture::new().await;
    f.fill("ads.example\ntracker.example\n");
    let filter =
        GlobalFilterConfig::BlockExcept { block: Vec::new(), allow: vec![LISTED.to_string()] };
    let (proxy, addr) = f.start(&[LIST], filter).await;

    assert_served(addr, LISTED).await;
    assert_served(addr, UNLISTED).await;
    assert_blocked(addr, "tracker.example").await;
    assert_eq!(f.blocked(proxy.id), ["tracker.example"]);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_update_reaches_a_running_proxy_without_a_reload() {
    let f = Fixture::new().await;
    let (proxy, addr) = f.start(&[LIST], GlobalFilterConfig::Off).await;
    assert_served(addr, LISTED).await;
    let before = f.proxies.snapshot(proxy.id).unwrap().config_generation;

    f.fill("ads.example\n");
    assert_blocked(addr, LISTED).await;
    assert_eq!(f.proxies.snapshot(proxy.id).unwrap().config_generation, before);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn lists_stay_on_with_an_override_and_after_a_reload() {
    let f = Fixture::new().await;
    f.fill("ads.example\n");
    let (mut proxy, addr) = f.start(&[LIST], GlobalFilterConfig::Off).await;

    f.proxies.set_override(proxy.id, Some(UPSTREAM.into())).await.unwrap();
    assert_blocked(addr, LISTED).await;
    assert_served(addr, UNLISTED).await;
    assert_eq!(f.blocked(proxy.id), [LISTED]);

    // A save rebuilds the override; the recorded hosts stay.
    f.proxies.reload(proxy.id).await.unwrap();
    assert_eq!(
        f.proxies.snapshot(proxy.id).unwrap().override_profile.as_deref(),
        Some(UPSTREAM)
    );
    assert_blocked(addr, LISTED).await;
    assert_eq!(f.proxies.blocked_hosts(proxy.id).unwrap()[0].count, 2);

    f.proxies.set_override(proxy.id, None).await.unwrap();
    assert_blocked(addr, LISTED).await;

    // Unticking the list applies to the running Proxy too.
    proxy.block_lists.clear();
    f.proxies.upsert_proxy(proxy).await.unwrap();
    assert_served(addr, LISTED).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_route_tester_names_the_list_and_records_nothing() {
    let f = Fixture::new().await;
    f.fill("ads.example\n");
    let (proxy, _) = f.start(&[LIST], GlobalFilterConfig::Off).await;

    let result = f.proxies.test_route_live(&proxy, LISTED, RouteInbound::Http).unwrap();
    assert!(result.blocked_by_filter);
    assert!(result.filter_reason.as_deref().unwrap().contains(LIST), "{result:?}");
    let result = f.proxies.test_route_live(&proxy, UNLISTED, RouteInbound::Http).unwrap();
    assert!(!result.blocked_by_filter);
    assert!(f.blocked(proxy.id).is_empty());

    // The static testers have no table.
    let result = ProxyManager::test_route(&proxy, LISTED, RouteInbound::Http).unwrap();
    assert!(!result.blocked_by_filter);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn routed_hosts_show_where_each_host_went() {
    let f = Fixture::new().await;
    f.fill("ads.example\n");
    let (mut proxy, addr) = f.start(&[LIST], GlobalFilterConfig::Off).await;
    let default = |host: &str| (host.to_string(), None, UPSTREAM.to_string());

    // A refused host was not routed.
    assert_blocked(addr, LISTED).await;
    assert_served(addr, UNLISTED).await;
    assert_served(addr, "NEWS.example.").await;
    assert_eq!(f.routed(proxy.id), [default(UNLISTED)]);
    assert_eq!(f.proxies.routed_hosts(proxy.id).unwrap()[0].count, 2);

    // A new rule shows on the next request, without a restart.
    let rule = r#"{ "name": "shop", "host_wildcard": "*.shop.example", "target": "block" }"#;
    proxy.routing.rules = vec![serde_json::from_str(rule).unwrap()];
    f.proxies.upsert_proxy(proxy.clone()).await.unwrap();
    let (status, _) = http_get(addr, "www.shop.example", 80).await;
    assert!(status.contains(" 403 "), "{status}");
    let shop = ("www.shop.example".to_string(), Some("shop".to_string()), "block".to_string());
    assert_eq!(f.routed(proxy.id), [shop, default(UNLISTED)]);

    f.proxies.clear_routed_hosts(proxy.id).unwrap();
    assert!(f.routed(proxy.id).is_empty());

    // The host is listed while its connection is still open.
    let mut open = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!("CONNECT {UNLISTED}:443 HTTP/1.1\r\nHost: {UNLISTED}:443\r\n\r\n");
    tokio::io::AsyncWriteExt::write_all(&mut open, request.as_bytes()).await.unwrap();
    for _ in 0..200 {
        if !f.routed(proxy.id).is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(f.routed(proxy.id), [default(UNLISTED)]);
    drop(open);
    f.finish().await;
}
