<script lang="ts">
  import { primaryTarget, targetColor } from "../colors";
  import { filterMode } from "../blockLists";
  import { formatTargetLabel, type TunnelLike } from "../routingRows";
  import type { Proxy, ProxyTrafficSnapshot, RouteTestResult } from "../types";
  import Icon from "./Icon.svelte";

  interface Props {
    proxy: Proxy;
    tunnels: readonly TunnelLike[];
    profileCounters: Record<string, ProxyTrafficSnapshot>;
    routeTest: RouteTestResult | null;
    running: boolean;
  }

  let { proxy, tunnels, profileCounters, routeTest, running }: Props = $props();
  let collapsed = $state(false);

  const uid = $props.id();

  const listenerText = $derived.by(() => {
    const parts: string[] = [];
    const { http_port, socks_port } = proxy.listeners;
    if (http_port > 0 && http_port === socks_port) {
      parts.push(`Mux :${http_port}`);
    } else {
      if (http_port > 0) parts.push(`HTTP :${http_port}`);
      if (socks_port > 0) parts.push(`SOCKS :${socks_port}`);
    }
    return parts.length > 0 ? parts : ["No listeners"];
  });

  const filterSummary = $derived.by(() => {
    const lists = proxy.block_lists ?? [];
    const mode = filterMode(proxy.filter, lists);
    if (proxy.block_private_networks && (mode === "off" || mode === "allow")) {
      return { label: "No private networks", active: true };
    }
    if (mode === "off") return { label: "Pass-through", active: false };
    if (lists.length > 0) return { label: `${lists.length} blocklist${lists.length === 1 ? "" : "s"}`, active: true };
    if (mode === "allow") return { label: "Allowlist", active: true };
    if (mode === "block_except") return { label: "Block + Except", active: true };
    return { label: "Blocklist", active: true };
  });

  const enabledRules = $derived(proxy.routing.rules.filter((r) => !r.disabled).length);

  interface Bucket {
    key: string;
    label: string;
    color: string;
    hits: number;
    pct: number;
    matched: boolean;
  }

  const buckets = $derived.by<Bucket[]>(() => {
    const keys = new Set<string>();
    keys.add(primaryTarget(proxy.routing.default));
    for (const r of proxy.routing.rules) {
      if (!r.disabled) keys.add(primaryTarget(r.target));
    }
    for (const k of Object.keys(profileCounters)) keys.add(k);
    if (routeTest && !routeTest.blocked_by_filter) {
      for (const t of routeTest.targets) keys.add(t.name);
    }

    const matchedNames = new Set(
      routeTest && !routeTest.blocked_by_filter ? routeTest.targets.map((t) => t.name) : [],
    );

    const list = [...keys].slice(0, 4).map((key) => ({
      key,
      label: formatTargetLabel(key, tunnels, proxy.profiles),
      color: targetColor(key, proxy.profiles),
      hits: profileCounters[key]?.hits ?? 0,
      matched: matchedNames.has(key),
    }));
    const total = list.reduce((sum, item) => sum + item.hits, 0);
    return list.map((item) => ({
      ...item,
      pct: total > 0 ? Math.round((item.hits / total) * 100) : 0,
    }));
  });

  const svgHeight = $derived(Math.max(126, buckets.length * 42 + 16));
  const midY = $derived(svgHeight / 2);

  function bucketY(index: number): number {
    const totalH = buckets.length * 36 + Math.max(0, buckets.length - 1) * 6;
    const start = (svgHeight - totalH) / 2;
    return start + index * 42;
  }

  function clip(text: string, max: number): string {
    return text.length > max ? `${text.slice(0, max - 1)}…` : text;
  }

  const isTracing = $derived(routeTest !== null);
  const blockedTrace = $derived(Boolean(routeTest?.blocked_by_filter));
</script>

<section class="card pipeline-card" aria-labelledby={`${uid}-pipe`}>
  <div class="card-head">
    <h2 id={`${uid}-pipe`}>
      <Icon name="routing" size={13} />
      Routing Pipeline
      <small class="muted">
        {#if blockedTrace}
          Blocked by global filter
        {:else if routeTest}
          Tracing {routeTest.matched_rule ?? "Default"} → {routeTest.targets.map((t) => formatTargetLabel(t.name, tunnels, proxy.profiles)).join(" → ")}
        {:else}
          {enabledRules} active {enabledRules === 1 ? "rule" : "rules"} · run Route Tester below to highlight a path
        {/if}
      </small>
    </h2>
    <button
      type="button"
      class="toggle-btn"
      aria-expanded={!collapsed}
      onclick={() => (collapsed = !collapsed)}
    >
      <Icon name={collapsed ? "chevron-right" : "chevron-down"} size={13} />
      {collapsed ? "Show diagram" : "Hide"}
    </button>
  </div>

  {#if !collapsed}
    <div class="diagram-surface">
      <svg
        class="pipe-svg"
        viewBox={`0 0 880 ${svgHeight}`}
        role="img"
        aria-label="Proxy routing pipeline diagram"
      >
        <!-- Stage 1 -> Stage 2 -->
        <path
          d={`M136,${midY} H192`}
          fill="none"
          stroke={isTracing ? "var(--accent)" : running ? "var(--accent)" : "var(--idle)"}
          stroke-width={isTracing ? 2.6 : 1.8}
          class:flow-anim={running || isTracing}
        />

        <!-- Stage 2 -> Stage 3 -->
        <path
          d={`M332,${midY} H388`}
          fill="none"
          stroke={blockedTrace ? "var(--alert)" : isTracing ? "var(--ok)" : running ? "var(--ok)" : "var(--idle)"}
          stroke-width={isTracing && !blockedTrace ? 2.6 : 1.8}
          stroke-dasharray={blockedTrace ? "4 4" : undefined}
          class:flow-anim={(running || isTracing) && !blockedTrace}
          opacity={blockedTrace ? 0.35 : 0.9}
        />

        <!-- Stage 3 -> Targets -->
        {#each buckets as bucket, idx (bucket.key)}
          {@const y = bucketY(idx) + 18}
          {@const dim = isTracing && (blockedTrace || !bucket.matched)}
          <path
            d={`M554,${midY} C594,${midY} 594,${y} 634,${y}`}
            fill="none"
            stroke={bucket.color}
            stroke-width={bucket.matched ? 2.8 : 1.8}
            class:flow-anim={running || bucket.matched}
            opacity={dim ? 0.2 : running || bucket.matched ? 0.92 : 0.55}
          />
        {/each}

        <!-- Stage 1: Listeners -->
        <rect
          x="10"
          y={midY - 34}
          width="126"
          height="68"
          rx="9"
          fill="var(--surface)"
          stroke={running || isTracing ? "var(--accent)" : "var(--border-strong)"}
          stroke-width="1.5"
        />
        <text x="73" y={midY - 12} text-anchor="middle" class="stage-kicker">LISTENERS</text>
        {#each listenerText as line, i (line)}
          <text x="73" y={midY + 6 + i * 16} text-anchor="middle" class="stage-mono">{line}</text>
        {/each}

        <!-- Stage 2: Global Filter -->
        <rect
          x="192"
          y={midY - 30}
          width="140"
          height="60"
          rx="9"
          fill="var(--surface)"
          stroke={blockedTrace ? "var(--alert)" : filterSummary.active ? "var(--accent)" : "var(--border-strong)"}
          stroke-width={blockedTrace ? 2 : 1.4}
        />
        <text x="262" y={midY - 8} text-anchor="middle" class="stage-kicker">GLOBAL FILTER</text>
        <text
          x="262"
          y={midY + 13}
          text-anchor="middle"
          class="stage-val"
          fill={blockedTrace ? "var(--alert)" : filterSummary.active ? "var(--text)" : "var(--ok)"}
        >
          {blockedTrace ? "Blocked" : filterSummary.label}
        </text>

        <!-- Stage 3: Auto Switch -->
        <g opacity={blockedTrace ? 0.32 : 1}>
          <rect
            x="388"
            y={midY - 34}
            width="166"
            height="68"
            rx="9"
            fill="var(--surface)"
            stroke={isTracing && !blockedTrace ? "var(--ok)" : "var(--accent)"}
            stroke-width={isTracing && !blockedTrace ? 2 : 1.5}
          />
          <text x="471" y={midY - 12} text-anchor="middle" class="stage-kicker" fill="var(--accent)">
            ROUTING
          </text>
          <text x="471" y={midY + 7} text-anchor="middle" class="stage-val">
            {clip(
              isTracing && !blockedTrace
                ? (routeTest?.matched_rule ?? "Default")
                : `${enabledRules} ${enabledRules === 1 ? "rule" : "rules"} + default`,
              21,
            )}
          </text>
          <text x="471" y={midY + 23} text-anchor="middle" class="stage-sub">
            {routeTest?.bypass_mitm ? "MITM bypassed" : "first match wins"}
          </text>
        </g>

        <!-- Stage 4: Targets -->
        {#each buckets as bucket, idx (bucket.key)}
          {@const y = bucketY(idx)}
          {@const dim = isTracing && (blockedTrace || !bucket.matched)}
          <g opacity={dim ? 0.25 : 1}>
            <rect
              x="634"
              y={y}
              width="234"
              height="36"
              rx="8"
              fill="var(--surface)"
              stroke={bucket.color}
              stroke-width={bucket.matched ? 2 : 1.3}
            />
            {#if bucket.pct > 0}
              <rect
                x="636"
                y={y + 2}
                width={Math.max(10, Math.round((bucket.pct / 100) * 230))}
                height="32"
                rx="6"
                fill={bucket.color}
                opacity="0.14"
              />
            {/if}
            <circle cx="649" cy={y + 18} r="4" fill={bucket.color} />
            <text x="660" y={y + 22} class="stage-val">{clip(bucket.label, 17)}</text>
            <text x="858" y={y + 22} text-anchor="end" class="stage-sub num">
              {bucket.hits > 0 ? `${bucket.hits} · ${bucket.pct}%` : bucket.matched ? "Matched" : "0 hits"}
            </text>
          </g>
        {/each}
      </svg>
    </div>
  {/if}
</section>

<style>
  .toggle-btn {
    min-height: 24px;
    padding: 2px 8px;
    font-size: 11.5px;
    background: transparent;
    border-color: transparent;
    color: var(--muted);
  }
  .toggle-btn:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .pipe-svg {
    display: block;
    width: 100%;
    height: auto;
    min-width: 640px;
  }
  .stage-kicker {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.07em;
    fill: var(--subtle);
  }
  .stage-val {
    font-size: 12px;
    font-weight: 600;
    fill: var(--text);
  }
  .stage-mono {
    font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    font-size: 11.5px;
    fill: var(--text);
  }
  .stage-sub {
    font-size: 10.5px;
    fill: var(--muted);
  }
</style>
