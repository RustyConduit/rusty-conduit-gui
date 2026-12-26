//! `conduit-core` — the catalogue of blocklists a [`Proxy`](crate::Proxy) can subscribe to.
//!
//! A Proxy stores catalogue ids, never URLs. This crate only describes the lists; it never
//! downloads them.

use serde::Serialize;

/// How the lists are grouped when the user picks them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockListGroup {
    /// HaGeZi's general lists. Each one contains the smaller ones, so a Proxy uses at most one.
    HageziMulti,
    /// HaGeZi's single-topic lists, which can be combined freely.
    HageziTargeted,
    Other,
}

/// One blocklist the app offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BlockListInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub group: BlockListGroup,
    /// Path under <https://raw.githubusercontent.com/>
    pub path: &'static str,
    pub homepage: &'static str,
}

const HAGEZI_HOMEPAGE: &str = "https://github.com/hagezi/dns-blocklists";

/// Every blocklist the app offers, in display order.
pub const BLOCK_LISTS: &[BlockListInfo] = &[
    BlockListInfo {
        id: "hagezi-light",
        title: "Light",
        description: "Relaxed blocking of ads and trackers",
        group: BlockListGroup::HageziMulti,
        path: "hagezi/dns-blocklists/main/wildcard/light-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-normal",
        title: "Normal",
        description: "Relaxed to balanced blocking",
        group: BlockListGroup::HageziMulti,
        path: "hagezi/dns-blocklists/main/wildcard/multi-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-pro",
        title: "Pro",
        description: "Balanced blocking",
        group: BlockListGroup::HageziMulti,
        path: "hagezi/dns-blocklists/main/wildcard/pro-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-pro-plus",
        title: "Pro++",
        description: "Balanced to aggressive blocking",
        group: BlockListGroup::HageziMulti,
        path: "hagezi/dns-blocklists/main/wildcard/pro.plus-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-ultimate",
        title: "Ultimate",
        description: "Aggressive blocking; may break sites",
        group: BlockListGroup::HageziMulti,
        path: "hagezi/dns-blocklists/main/wildcard/ultimate-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-tif",
        title: "Threat Intelligence Feeds",
        description: "Malware, phishing and scam sites; a large list",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/tif-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-fake",
        title: "Fake",
        description: "Fake shops, scams and rip-offs",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/fake-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-popupads",
        title: "Pop-Up Ads",
        description: "Annoying and malicious pop-ups",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/popupads-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-bypass",
        title: "DoH/VPN/Tor/Proxy Bypass",
        description: "Encrypted DNS, VPN, Tor and proxy services, Tailscale included",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/doh-vpn-proxy-bypass-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-nosafesearch",
        title: "Safesearch not supported",
        description: "Search engines without Safesearch",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/nosafesearch-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-dyndns",
        title: "Dynamic DNS",
        description: "Dynamic DNS services, such as duckdns.org",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/dyndns-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-hoster",
        title: "Badware Hoster",
        description: "Free hosting often used for malware",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/hoster-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-piracy",
        title: "Anti Piracy",
        description: "Piracy sites",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/anti.piracy-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-gambling",
        title: "Gambling",
        description: "Gambling sites; a large list",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/gambling-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "hagezi-social",
        title: "Social Networks",
        description: "Facebook, Reddit, X and others",
        group: BlockListGroup::HageziTargeted,
        path: "hagezi/dns-blocklists/main/wildcard/social-onlydomains.txt",
        homepage: HAGEZI_HOMEPAGE,
    },
    BlockListInfo {
        id: "stevenblack",
        title: "Steven Black",
        description: "Ads and malware; blocks exact names only",
        group: BlockListGroup::Other,
        path: "StevenBlack/hosts/master/hosts",
        homepage: "https://github.com/StevenBlack/hosts",
    },
    BlockListInfo {
        id: "adguard-dns",
        title: "AdGuard DNS filter",
        description: "Ads and trackers; draws on EasyList and EasyPrivacy",
        group: BlockListGroup::Other,
        path: "AdguardTeam/AdGuardSDNSFilter/gh-pages/Filters/filter.txt",
        homepage: "https://github.com/AdguardTeam/AdGuardSDNSFilter",
    },
];

/// The catalogue entry with this id.
pub fn block_list(id: &str) -> Option<&'static BlockListInfo> {
    BLOCK_LISTS.iter().find(|list| list.id == id)
}

/// Every catalogue id, in order: the names for `Blocklists::new`.
pub fn block_list_ids() -> Vec<String> {
    BLOCK_LISTS.iter().map(|list| list.id.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_conduit_engine::blocklist::Blocklists;
    use std::collections::BTreeSet;

    #[test]
    fn catalogue_ids_and_paths_are_unique_and_clean() {
        assert_eq!(BLOCK_LISTS.len(), 17);
        let ids: BTreeSet<_> = BLOCK_LISTS.iter().map(|l| l.id).collect();
        let paths: BTreeSet<_> = BLOCK_LISTS.iter().map(|l| l.path).collect();
        assert_eq!(ids.len(), BLOCK_LISTS.len());
        assert_eq!(paths.len(), BLOCK_LISTS.len());
        for list in BLOCK_LISTS {
            assert!(!list.path.contains("..") && !list.path.contains(' '), "{}", list.path);
            assert!(!list.path.starts_with('/'), "{}", list.path);
        }
    }

    #[test]
    fn catalogue_groups() {
        let count = |group| BLOCK_LISTS.iter().filter(|l| l.group == group).count();
        assert_eq!(count(BlockListGroup::HageziMulti), 5);
        assert_eq!(count(BlockListGroup::HageziTargeted), 10);
        assert_eq!(count(BlockListGroup::Other), 2);
    }

    #[test]
    fn lookup_by_id() {
        assert_eq!(block_list("hagezi-pro-plus").unwrap().title, "Pro++");
        assert_eq!(block_list("nope"), None);
    }

    #[test]
    fn engine_accepts_the_catalogue() {
        let lists = Blocklists::new(block_list_ids()).unwrap();
        assert_eq!(lists.names(), block_list_ids());
    }
}
