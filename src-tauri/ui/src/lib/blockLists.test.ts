import { describe, test } from "node:test";
import assert from "node:assert/strict";

import {
  BLOCK_LIST_IDS,
  EMPTY_STASH,
  blockListsError,
  exceptionsFor,
  filterFor,
  filterMode,
  filterRules,
  hasSubdomains,
  listName,
  stateText,
  toggleList,
  withException,
  withFilter,
  withMode,
  withoutMulti,
  type FilterStash,
  type ProxyFilter,
  type ProxyFilterMode,
} from "./blockLists.ts";
import { formatAgo } from "./format.ts";
import type { BlockListView, Proxy } from "./types.ts";

const LISTS = ["hagezi-pro", "hagezi-tif"];

/** Runs mode switches one after another, as one editor does. */
function switchThrough(start: ProxyFilter, ...modes: ProxyFilterMode[]): ProxyFilter {
  let current = start;
  let stash: FilterStash = EMPTY_STASH;
  for (const mode of modes) {
    const next = withMode(current, mode, stash);
    current = { filter: next.filter, lists: next.lists };
    stash = next.stash;
  }
  return current;
}

describe("filterMode", () => {
  test("reads the stored mode, also without rules", () => {
    assert.equal(filterMode("off", []), "off");
    assert.equal(filterMode({ allow: [] }, []), "allow");
    assert.equal(filterMode({ allow: ["a.example"] }, []), "allow");
    assert.equal(filterMode({ block: [] }, []), "block");
    assert.equal(filterMode({ block: ["a.example"] }, LISTS), "block");
    assert.equal(filterMode({ block_except: { block: [], allow: [] } }, []), "block_except");
    assert.equal(filterMode({ block_except: { block: [], allow: ["a.example"] } }, LISTS), "block_except");
  });

  test("off with lists is a blocklist", () => {
    assert.equal(filterMode("off", LISTS), "block");
  });

  test("every mode survives a round trip through its stored form", () => {
    for (const mode of ["off", "allow", "block", "block_except"] as const) {
      assert.equal(filterMode(filterFor(mode, [], []), []), mode);
    }
    assert.deepEqual(filterRules({ block_except: { block: ["b"], allow: ["a"] } }), { block: ["b"], allow: ["a"] });
  });
});

describe("withMode", () => {
  const blocking: ProxyFilter = { filter: { block: ["b.example"] }, lists: LISTS };

  test("Disabled and Allowlist clear the lists, and switching back restores them", () => {
    assert.deepEqual(switchThrough(blocking, "off"), { filter: "off", lists: [] });
    assert.deepEqual(switchThrough(blocking, "off", "block"), blocking);
    assert.deepEqual(switchThrough(blocking, "allow"), { filter: { allow: [] }, lists: [] });
    assert.deepEqual(switchThrough(blocking, "allow", "block"), blocking);
    assert.deepEqual(switchThrough(blocking, "allow", "off", "block"), blocking);
  });

  test("Blocklist + Exceptions keeps the lists and restores both rule lists", () => {
    const both: ProxyFilter = {
      filter: { block_except: { block: [], allow: ["ok.example"] } },
      lists: LISTS,
    };
    assert.deepEqual(switchThrough(blocking, "block_except"), {
      filter: { block_except: { block: ["b.example"], allow: [] } },
      lists: LISTS,
    });
    assert.deepEqual(switchThrough(both, "block"), { filter: { block: [] }, lists: LISTS });
    assert.deepEqual(switchThrough(both, "block", "block_except"), both);
    assert.deepEqual(switchThrough(both, "off", "block_except"), both);
  });

  test("lists removed by the user do not come back", () => {
    const first = withMode(blocking, "off", EMPTY_STASH);
    const back = withMode(first, "block", first.stash);
    const cleared = withMode({ filter: back.filter, lists: [] }, "off", back.stash);
    assert.deepEqual(withMode(cleared, "block", cleared.stash).lists, []);
  });

  test("choosing the current mode changes nothing", () => {
    assert.deepEqual(switchThrough({ filter: "off", lists: LISTS }, "block"), { filter: "off", lists: LISTS });
  });
});

describe("toggleList", () => {
  test("adds in display order and removes", () => {
    assert.deepEqual(toggleList(["stevenblack"], "hagezi-tif"), ["hagezi-tif", "stevenblack"]);
    assert.deepEqual(toggleList(["hagezi-tif", "stevenblack"], "hagezi-tif"), ["stevenblack"]);
  });

  test("keeps one Multi list at a time", () => {
    assert.deepEqual(toggleList(LISTS, "hagezi-light"), ["hagezi-light", "hagezi-tif"]);
    assert.deepEqual(withoutMulti(LISTS), ["hagezi-tif"]);
  });
});

test("withFilter drops empty lists, and an undone edit equals the saved Proxy", () => {
  const saved = { name: "Work", filter: { block: [] }, block_lists: LISTS, socks_block_web: false } as unknown as Proxy;
  const cleared = withFilter(saved, { filter: "off", lists: [] });
  assert.ok(!("block_lists" in cleared));
  const restored = withFilter(cleared, { filter: { block: [] }, lists: LISTS });
  assert.equal(JSON.stringify(restored), JSON.stringify(saved));
});

test("blockListsError mirrors the backend", () => {
  assert.equal(blockListsError({ block: [] }, BLOCK_LIST_IDS.slice(4)), null);
  assert.equal(blockListsError({ allow: [] }, LISTS), null);
  assert.equal(blockListsError({ allow: ["a.example"] }, []), null);
  assert.match(blockListsError("off", ["nope"]) ?? "", /does not know/);
  assert.match(blockListsError("off", ["hagezi-tif", "hagezi-tif"]) ?? "", /twice/);
  assert.match(blockListsError("off", ["hagezi-light", "hagezi-pro"]) ?? "", /only one/);
  assert.match(blockListsError({ allow: ["a.example"] }, LISTS) ?? "", /Allowlist/);
});

describe("exceptionsFor", () => {
  test("a plain host, also with subdomains", () => {
    assert.deepEqual(exceptionsFor("a.ads.example.com", false, []), ["a.ads.example.com"]);
    assert.deepEqual(exceptionsFor("a.ads.example.com", true, []), ["a.ads.example.com", "*.a.ads.example.com"]);
  });

  test("adds only what is missing", () => {
    assert.deepEqual(exceptionsFor("ok.example", true, ["OK.example."]), ["*.ok.example"]);
    assert.deepEqual(exceptionsFor("ok.example", true, ["ok.example", "*.ok.example"]), []);
    assert.deepEqual(exceptionsFor("ok.example", false, ["*.ok.example"]), ["ok.example"]);
  });

  test("upper case and a trailing dot are the same name", () => {
    assert.deepEqual(exceptionsFor(" OK.Example. ", true, []), ["ok.example", "*.ok.example"]);
    assert.deepEqual(exceptionsFor("OK.Example", false, ["ok.example"]), []);
  });

  test("an address has no subdomains", () => {
    assert.deepEqual(exceptionsFor("192.0.2.1", true, []), ["192.0.2.1"]);
    assert.deepEqual(exceptionsFor("2001:db8::1", true, []), ["2001:db8::1"]);
    for (const rule of ["192.0.2.1", "[2001:db8::1]", "192.0.2.0/24", "*.ok.example"]) assert.ok(!hasSubdomains(rule), rule);
    assert.ok(hasSubdomains("ok.example"));
  });
});

test("withException switches the mode and keeps lists and rules", () => {
  const stash = { ...EMPTY_STASH, allow: ["old.example"] };
  const next = withException({ filter: { block: ["b.example"] }, lists: LISTS }, "ok.example", false, stash);
  assert.deepEqual(next.filter, { block_except: { block: ["b.example"], allow: ["old.example", "ok.example"] } });
  assert.deepEqual(next.lists, LISTS);
  assert.deepEqual(withException(next, "ok.example", false, next.stash).filter, next.filter);
  assert.deepEqual(withException({ filter: "off", lists: LISTS }, "ok.example", true, EMPTY_STASH).filter, {
    block_except: { block: [], allow: ["ok.example", "*.ok.example"] },
  });
});

describe("stateText", () => {
  const NOW = 1_800_000_000;
  const list: BlockListView = {
    id: "hagezi-pro",
    title: "Pro",
    description: "",
    group: "hagezi_multi",
    url: "",
    homepage: "",
    in_use: false,
    downloading: false,
    names: 0,
    updated_at: null,
    checked_at: null,
    error: null,
  };

  test("each state", () => {
    assert.equal(stateText(list, false, NOW).text, "Not downloaded");
    assert.equal(stateText(list, true, NOW).text, "Downloads when you save");
    assert.equal(stateText({ ...list, in_use: true }, true, NOW).text, "Not downloaded");
    assert.equal(stateText({ ...list, downloading: true, error: "x" }, true, NOW).text, "Downloading…");
    assert.deepEqual(stateText({ ...list, names: 5, error: "no network" }, true, NOW), { text: "no network", tone: "alert" });
    const ready = { ...list, names: 198_106, updated_at: NOW - 7_200 };
    assert.equal(stateText(ready, true, NOW).text, `${(198_106).toLocaleString()} names · updated 2 h ago`);
  });

  test("listName adds the project outside the picker", () => {
    assert.equal(listName("hagezi-pro", [list]), "HaGeZi Pro");
    assert.equal(listName("stevenblack", [{ ...list, id: "stevenblack", title: "Steven Black", group: "other" }]), "Steven Black");
    assert.equal(listName("gone", [list]), "gone");
  });

  test("formatAgo", () => {
    assert.equal(formatAgo(NOW + 30, NOW), "just now");
    assert.equal(formatAgo(NOW - 59, NOW), "just now");
    assert.equal(formatAgo(NOW - 60, NOW), "1 min ago");
    assert.equal(formatAgo(NOW - 3_600, NOW), "1 h ago");
    assert.equal(formatAgo(NOW - 86_399, NOW), "23 h ago");
    assert.equal(formatAgo(NOW - 86_400, NOW), "1 day ago");
    assert.equal(formatAgo(NOW - 172_800, NOW), "2 days ago");
  });
});
