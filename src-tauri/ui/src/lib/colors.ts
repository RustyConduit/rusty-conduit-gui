// Semantic color mapping for routing targets and upstream profiles.

import type { UpstreamProfile } from "./types.ts";
import { FORWARD_TARGET_PREFIX, TUNNEL_TARGET_PREFIX } from "./validate.ts";

const HEX_COLOR_RE = /^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/;

/** CSS color for a routing target: user-chosen upstream color, or a semantic token. */
export function targetColor(
  target: string,
  profiles: readonly Pick<UpstreamProfile, "name" | "color" | "kind">[],
): string {
  if (target === "direct") return "var(--ok)";
  if (target === "block") return "var(--alert)";
  if (target.startsWith(TUNNEL_TARGET_PREFIX) || target.startsWith(FORWARD_TARGET_PREFIX)) {
    return "var(--ssh)";
  }
  const upstream = profiles.find((p) => p.name === target);
  if (upstream?.color && HEX_COLOR_RE.test(upstream.color.trim())) {
    return upstream.color.trim();
  }
  if (upstream?.kind.type === "tunnel") return "var(--ssh)";
  if (upstream?.kind.type === "composite") return "var(--composite)";
  return "var(--accent)";
}

/** First concrete target name from a single target or failover chain. */
export function primaryTarget(target: string | readonly string[] | undefined): string {
  if (target === undefined) return "direct";
  return typeof target === "string" ? target : (target[0] ?? "direct");
}
