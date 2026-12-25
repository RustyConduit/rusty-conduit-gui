// The rules of a Proxy's Filter tab: the stored filter mode, the chosen blocklists, and how a
// list's state reads. Pure functions, so they are tested without a window.

import { formatAgo } from "./format.ts";
import type { BlockListGroup, BlockListView, GlobalFilterConfig, Proxy } from "./types.ts";
import { isIpAddress } from "./validate.ts";

export type ProxyFilterMode = "off" | "allow" | "block" | "block_except";

/** The offered ids in display order. Mirrors `BLOCK_LISTS` in `crates/conduit-core`. */
const LISTS_BY_GROUP: Record<BlockListGroup, readonly string[]> = {
  hagezi_multi: ["hagezi-light", "hagezi-normal", "hagezi-pro", "hagezi-pro-plus", "hagezi-ultimate"],
  hagezi_targeted: [
    "hagezi-tif",
    "hagezi-fake",
    "hagezi-popupads",
    "hagezi-bypass",
    "hagezi-nosafesearch",
    "hagezi-dyndns",
    "hagezi-hoster",
    "hagezi-piracy",
    "hagezi-gambling",
    "hagezi-social",
  ],
  other: ["stevenblack", "adguard-dns"],
};

export const BLOCK_LIST_IDS: readonly string[] = [
  ...LISTS_BY_GROUP.hagezi_multi,
  ...LISTS_BY_GROUP.hagezi_targeted,
  ...LISTS_BY_GROUP.other,
];

export const isMultiList = (id: string): boolean => LISTS_BY_GROUP.hagezi_multi.includes(id);

/** A Proxy's filter as the editor changes it: the stored mode with its rules, plus the lists. */
export interface ProxyFilter {
  filter: GlobalFilterConfig;
  lists: readonly string[];
}

/** What a mode switch took out of the draft, so switching back in the same editor restores it. */
export interface FilterStash {
  allow: string[];
  block: string[];
  lists: readonly string[];
}

export const EMPTY_STASH: FilterStash = { allow: [], block: [], lists: [] };

/** The mode a Proxy is in. It is stored, never guessed from which rules exist. */
export function filterMode(filter: GlobalFilterConfig, lists: readonly string[]): ProxyFilterMode {
  // Lists block on their own, so "off" with lists is a blocklist without own rules.
  if (filter === "off") return lists.length > 0 ? "block" : "off";
  if ("block_except" in filter) return "block_except";
  return "allow" in filter ? "allow" : "block";
}

export function filterRules(filter: GlobalFilterConfig): { allow: string[]; block: string[] } {
  if (filter === "off") return { allow: [], block: [] };
  if ("block_except" in filter) return filter.block_except;
  return "allow" in filter ? { allow: filter.allow, block: [] } : { allow: [], block: filter.block };
}

/** The stored filter for a mode. A mode keeps its own shape even without rules. */
export function filterFor(mode: ProxyFilterMode, allow: string[], block: string[]): GlobalFilterConfig {
  switch (mode) {
    case "off":
      return "off";
    case "allow":
      return { allow };
    case "block":
      return { block };
    case "block_except":
      return { block_except: { block, allow } };
  }
}

/** Switches the mode. Only the Blocklist modes keep lists; what the new mode drops goes to the stash. */
export function withMode(
  current: ProxyFilter,
  mode: ProxyFilterMode,
  stash: FilterStash,
): ProxyFilter & { stash: FilterStash } {
  const from = filterMode(current.filter, current.lists);
  if (from === mode) return { ...current, stash };
  const rules = filterRules(current.filter);
  const blocks = from === "block" || from === "block_except";
  const kept: FilterStash = {
    allow: from === "allow" || from === "block_except" ? rules.allow : stash.allow,
    block: blocks ? rules.block : stash.block,
    lists: blocks ? current.lists : stash.lists,
  };
  return {
    filter: filterFor(mode, kept.allow, kept.block),
    lists: mode === "block" || mode === "block_except" ? kept.lists : [],
    stash: kept,
  };
}

/** Display order, so picking the same lists in another order is not a change. */
function inOrder(lists: readonly string[]): string[] {
  const rank = (id: string) => {
    const index = BLOCK_LIST_IDS.indexOf(id);
    return index === -1 ? BLOCK_LIST_IDS.length : index;
  };
  return [...lists].sort((a, b) => rank(a) - rank(b));
}

/** Adds or removes one list. A HaGeZi Multi list replaces the one chosen before. */
export function toggleList(lists: readonly string[], id: string): string[] {
  if (lists.includes(id)) return lists.filter((other) => other !== id);
  return inOrder([...(isMultiList(id) ? withoutMulti(lists) : lists), id]);
}

/** The "None" choice of the HaGeZi Multi group. */
export const withoutMulti = (lists: readonly string[]): string[] => lists.filter((id) => !isMultiList(id));

/** Puts a filter into a Proxy as the backend stores it: no `block_lists` field without lists. */
export function withFilter(proxy: Proxy, { filter, lists }: ProxyFilter): Proxy {
  // The field order matches the backend's, so an edit that is undone equals the saved Proxy again.
  const fields = Object.entries(proxy).flatMap(([key, value]): [string, unknown][] => {
    if (key === "block_lists") return [];
    if (key !== "filter") return [[key, value]];
    return lists.length > 0 ? [["filter", filter], ["block_lists", [...lists]]] : [["filter", filter]];
  });
  return Object.fromEntries(fields) as unknown as Proxy;
}

/** Whether a rule names a plain domain, so that its subdomains can be allowed with it. */
export function hasSubdomains(rule: string): boolean {
  const text = rule.trim();
  return !text.startsWith("*.") && !text.includes("/") && !isIpAddress(text.replace(/^\[(.*)\]$/, "$1"));
}

const ruleKey = (rule: string): string => rule.trim().toLowerCase().replace(/\.$/, "");

/** The exceptions to add so that `host` is allowed: only those that `existing` does not have yet. */
export function exceptionsFor(host: string, includeSubdomains: boolean, existing: readonly string[]): string[] {
  const name = ruleKey(host);
  const wanted = includeSubdomains && hasSubdomains(name) ? [name, `*.${name}`] : [name];
  const present = new Set(existing.map(ruleKey));
  return wanted.filter((rule) => !present.has(rule));
}

/** Allows one blocked site: switches to Blocklist + Exceptions, keeps the lists, and adds the exception. */
export function withException(
  current: ProxyFilter,
  host: string,
  includeSubdomains: boolean,
  stash: FilterStash,
): ProxyFilter & { stash: FilterStash } {
  const next = withMode(current, "block_except", stash);
  const { allow, block } = filterRules(next.filter);
  const added = exceptionsFor(host, includeSubdomains, allow);
  return { ...next, filter: filterFor("block_except", [...allow, ...added], block) };
}

/** A list's name outside the picker, where its group is not shown. Same as the backend's. */
export function listName(id: string, lists: readonly BlockListView[]): string {
  const list = lists.find((known) => known.id === id);
  if (!list) return id;
  return list.group === "other" ? list.title : `HaGeZi ${list.title}`;
}

/** Why the backend would refuse these lists, or null. Mirrors `check_block_lists`. */
export function blockListsError(filter: GlobalFilterConfig, lists: readonly string[]): string | null {
  const seen = new Set<string>();
  for (const id of lists) {
    if (!BLOCK_LIST_IDS.includes(id)) return `This version does not know the blocklist "${id}". Remove it.`;
    if (seen.has(id)) return `The blocklist "${id}" is selected twice.`;
    seen.add(id);
  }
  if (lists.filter(isMultiList).length > 1) return "Pick only one HaGeZi Multi list.";
  if (filter !== "off" && "allow" in filter && filter.allow.length > 0 && lists.length > 0) {
    return "Allowlist mode already blocks everything else, so it cannot be combined with blocklists.";
  }
  return null;
}

export interface ListState {
  text: string;
  tone: "idle" | "busy" | "alert";
}

/** A list's state in one line. `chosen` means it is picked in the editor, saved or not. */
export function stateText(list: BlockListView, chosen: boolean, nowSeconds = Date.now() / 1000): ListState {
  if (list.downloading) return { text: "Downloading…", tone: "busy" };
  if (list.error !== null) return { text: list.error, tone: "alert" };
  if (list.names > 0) {
    const names = `${list.names.toLocaleString()} ${list.names === 1 ? "name" : "names"}`;
    const updated = list.updated_at === null ? "" : ` · updated ${formatAgo(list.updated_at, nowSeconds)}`;
    return { text: names + updated, tone: "idle" };
  }
  return { text: chosen && !list.in_use ? "Downloads when you save" : "Not downloaded", tone: "idle" };
}
