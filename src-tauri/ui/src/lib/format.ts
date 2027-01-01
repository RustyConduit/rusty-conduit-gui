// Pure display helpers shared by the shell components.

import type { ExternalTomlChange, ListenerInfo, OpenSshBinaryInfo, SessionState } from "./types";

export type StatusTone = "ok" | "busy" | "alert" | "idle";

export interface StatusDisplay {
  glyph: "●" | "◐" | "!" | "○";
  label: string;
  tone: StatusTone;
}

export function statusOf(state: SessionState): StatusDisplay {
  switch (state.state) {
    case "connected":
      return { glyph: "●", label: "Connected", tone: "ok" };
    case "starting":
      return { glyph: "◐", label: "Starting", tone: "busy" };
    case "reconnecting":
      return { glyph: "◐", label: `Reconnecting (try ${state.attempt})`, tone: "busy" };
    case "waiting_for_network":
      return { glyph: "◐", label: "Waiting for network", tone: "busy" };
    case "locked":
      return { glyph: "!", label: "Vault locked", tone: "alert" };
    case "awaiting_host_key":
      return { glyph: "!", label: "Host key needs approval", tone: "alert" };
    case "needs_attention":
      return { glyph: "!", label: "Needs attention", tone: "alert" };
    case "failed":
      return { glyph: "!", label: "Failed", tone: "alert" };
    case "stopped":
      return { glyph: "○", label: "Stopped", tone: "idle" };
  }
}

/** True while a supervisor is running, so the session can be stopped. */
export function isActive(state: SessionState): boolean {
  return !["stopped", "locked", "needs_attention", "failed"].includes(state.state);
}

export interface ProxyUrl {
  label: "HTTP" | "SOCKS";
  url: string;
}

// A wildcard bind address is not something a client can connect to.
function clientAddr(addr: string): string {
  if (addr.startsWith("0.0.0.0:")) return `127.0.0.1:${addr.slice("0.0.0.0:".length)}`;
  if (addr.startsWith("[::]:")) return `[::1]:${addr.slice("[::]:".length)}`;
  return addr;
}

/** Proxy URLs a client can use for a listener, matching the tray. SOCKS is `socks5h://` so DNS stays remote. */
export function proxyUrls(listener: ListenerInfo): ProxyUrl[] {
  const addr = clientAddr(listener.addr);
  const role = listener.role.toLowerCase();
  const urls: ProxyUrl[] = [];
  if (role.includes("http")) urls.push({ label: "HTTP", url: `http://${addr}` });
  if (role.includes("socks")) urls.push({ label: "SOCKS", url: `socks5h://${addr}` });
  return urls;
}

export function stateReason(state: SessionState): string | null {
  return state.state === "needs_attention" || state.state === "failed" ? state.reason : null;
}

export function formatBytes(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${unit === 0 ? value : value.toFixed(1)} ${units[unit]}`;
}

/**
 * A Proxy's traffic as its user sees it. The engine counts from the Proxy's side: `bytes_in` is
 * what clients sent to it, and `bytes_out` is what it sent back to them.
 */
export function clientTraffic(counter: { bytes_in: number; bytes_out: number }): { down: string; up: string } {
  return { down: formatBytes(counter.bytes_out), up: formatBytes(counter.bytes_in) };
}

export function formatUptime(seconds: number): string {
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = seconds % 60;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}

export function formatTime(epochSeconds: number): string {
  return new Date(epochSeconds * 1000).toLocaleTimeString([], { hour12: false });
}

/** Local-timezone `YYYY-MM-DD HH:MM:SS` for fixed-width log rows. */
export function formatDateTime(epochSeconds: number): string {
  const d = new Date(epochSeconds * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return (
    `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ` +
    `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`
  );
}

const LEADING_TS_RE =
  /^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?\s+/;

/** Removes a leading ISO/RFC 3339 timestamp from a log line so the drawer's local datetime is not duplicated. */
export function stripLeadingTimestamp(text: string): string {
  return text.replace(LEADING_TS_RE, "");
}

export function formatDate(epochSeconds: number): string {
  return new Date(epochSeconds * 1000).toLocaleDateString([], {
    year: "numeric",
    month: "short",
    day: "numeric",
  });
}

/** How long ago a moment was, such as `2 h ago`. */
export function formatAgo(epochSeconds: number, nowSeconds = Date.now() / 1000): string {
  const seconds = Math.max(0, nowSeconds - epochSeconds);
  if (seconds < 60) return "just now";
  if (seconds < 3_600) return `${Math.floor(seconds / 60)} min ago`;
  if (seconds < 86_400) return `${Math.floor(seconds / 3_600)} h ago`;
  const days = Math.floor(seconds / 86_400);
  return `${days} ${days === 1 ? "day" : "days"} ago`;
}

export type LogLevel = "error" | "warn" | "info" | "debug";
export type LogFilter = "all" | LogLevel;

const LEVEL_RANK: Record<LogLevel, number> = { error: 0, warn: 1, info: 2, debug: 3 };
const LEVEL_RE = /\b(ERROR|FATAL|WARN(?:ING)?|INFO|DEBUG|TRACE|VERBOSE)\b|"level"\s*:\s*"(\w+)"/;

/** Log lines have no level field, so it is read from the text. Unmarked lines count as info. */
export function logLevel(text: string): LogLevel {
  const match = LEVEL_RE.exec(text);
  const word = (match?.[1] ?? match?.[2] ?? "").toUpperCase();
  if (word === "ERROR" || word === "FATAL") return "error";
  if (word.startsWith("WARN")) return "warn";
  if (word === "DEBUG" || word === "TRACE" || word === "VERBOSE") return "debug";
  return "info";
}

export function passesLevel(level: LogLevel, filter: LogFilter): boolean {
  return filter === "all" || LEVEL_RANK[level] <= LEVEL_RANK[filter];
}

export interface CheckStatus {
  tone: "ok" | "busy" | "alert";
  label: string;
}

/** How an `ssh` program check reads at a glance. A supported version with a limit is amber. */
export function checkStatus(info: OpenSshBinaryInfo): CheckStatus {
  if (info.supported) return { tone: info.note ? "busy" : "ok", label: "Supported" };
  if (info.major !== null) return { tone: "busy", label: "Version too old" };
  if (info.resolved_path !== null) return { tone: "alert", label: "Not usable" };
  return { tone: "alert", label: "Not found" };
}

/** CAs that expire within this many days are flagged. */
export const CA_EXPIRY_WARNING_DAYS = 30;

export interface CaExpiry {
  tone: StatusTone;
  label: string;
}

/** How soon a CA expires, as of `nowSeconds`. Sessions using an expired CA will not start. */
export function caExpiry(notAfter: number, nowSeconds = Date.now() / 1000): CaExpiry {
  const days = Math.floor((notAfter - nowSeconds) / 86_400);
  if (notAfter <= nowSeconds) return { tone: "alert", label: "Expired" };
  if (days < 1) return { tone: "busy", label: "Expires today" };
  if (days <= CA_EXPIRY_WARNING_DAYS) {
    return { tone: "busy", label: `Expires in ${days} ${days === 1 ? "day" : "days"}` };
  }
  return { tone: "ok", label: `Expires ${formatDate(notAfter)}` };
}

/** Where a linked file would send a password, such as `https://alice@proxy.example:443`. */
export function externalTomlUpstream(upstream: NonNullable<ExternalTomlChange["upstream"]>): string {
  const { kind, host, port, username } = upstream;
  const bare = host ?? "an unknown host";
  const shown = bare.includes(":") && !bare.startsWith("[") ? `[${bare}]` : bare;
  const url = `${kind.type}://${username ? `${username}@` : ""}${shown}${port === null ? "" : `:${port}`}`;
  return kind.type === "https" && kind.tls_insecure_skip_verify ? `${url} without checking its certificate` : url;
}

/** `current` followed by `incoming`, keeping the newest `max` items. Returns `current` itself when `incoming` is empty. */
export function appendBounded<T>(current: T[], incoming: T[], max: number): T[] {
  if (incoming.length === 0) return current;
  const merged = current.concat(incoming);
  return merged.length > max ? merged.slice(merged.length - max) : merged;
}
