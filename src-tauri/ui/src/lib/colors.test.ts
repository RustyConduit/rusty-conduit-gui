import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { primaryTarget, targetColor } from "./colors.ts";
import type { UpstreamProfile } from "./types.ts";

const profiles: Pick<UpstreamProfile, "name" | "color" | "kind">[] = [
  { name: "corp", color: "#8b5cf6", kind: { type: "http" } },
  { name: "plain", color: null, kind: { type: "socks5" } },
  { name: "combo", color: null, kind: { type: "composite", http: "direct", https: "direct", fallback: "direct" } },
  { name: "badcolor", color: "javascript:alert(1)", kind: { type: "http" } },
];

describe("colors", () => {
  test("maps built-in and tunnel targets to semantic CSS variables", () => {
    assert.equal(targetColor("direct", profiles), "var(--ok)");
    assert.equal(targetColor("block", profiles), "var(--alert)");
    assert.equal(targetColor("@tunnel:abc", profiles), "var(--ssh)");
    assert.equal(targetColor("@forward:abc:def", profiles), "var(--ssh)");
  });

  test("uses valid hex profile colors and falls back safely for invalid or missing colors", () => {
    assert.equal(targetColor("corp", profiles), "#8b5cf6");
    assert.equal(targetColor("plain", profiles), "var(--accent)");
    assert.equal(targetColor("combo", profiles), "var(--composite)");
    assert.equal(targetColor("badcolor", profiles), "var(--accent)");
  });

  test("extracts primary target from string or failover chain", () => {
    assert.equal(primaryTarget("direct"), "direct");
    assert.equal(primaryTarget(["corp", "direct"]), "corp");
    assert.equal(primaryTarget(undefined), "direct");
  });
});
