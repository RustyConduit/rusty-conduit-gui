<script lang="ts">
  import { targetColor } from "../colors";
  import { clientTraffic, formatBytes, isActive, statusOf } from "../format";
  import { formatTargetLabel } from "../routingRows";
  import { store } from "../stores.svelte";
  import { aggregateSamples } from "../telemetry";
  import { FORWARD_TARGET_PREFIX, TUNNEL_TARGET_PREFIX } from "../validate";
  import Icon from "./Icon.svelte";
  import { proxyActive, proxyMode, proxyStatusOf } from "./ProxyEditor.svelte";
  import TrafficSparkline from "./TrafficSparkline.svelte";

  interface Props {
    onNewProxy: () => void;
  }

  let { onNewProxy }: Props = $props();

  let hoveredNode = $state<string | null>(null);

  const runningProxies = $derived(store.proxies.filter((p) => proxyActive(p.snapshot.state)));
  const runningTunnels = $derived(store.tunnels.filter((t) => isActive(t.snapshot.state)));
  const anyRunning = $derived(runningProxies.length > 0 || runningTunnels.length > 0);
  const allTunnels = $derived(store.tunnels.map((t) => t.profile));

  const totals = $derived.by(() => {
    let activeConns = 0;
    let hits = 0;
    let downBytes = 0;
    let upBytes = 0;
    for (const p of store.proxies) {
      for (const c of Object.values(p.snapshot.profile_counters)) {
        activeConns += c.active;
        hits += c.hits;
        downBytes += c.bytes_out;
        upBytes += c.bytes_in;
      }
    }
    for (const t of store.tunnels) {
      activeConns += t.snapshot.stats.active_connections;
    }
    return { activeConns, hits, downBytes, upBytes };
  });

  const aggregateRates = $derived(
    aggregateSamples([
      ...store.proxies.map((p) => store.proxyRates(p.profile.id)),
      ...store.tunnels.map((t) => store.tunnelRates(t.profile.id)),
    ]),
  );

  const totalBlockedDomains = $derived(
    store.blockLists.filter((l) => l.in_use).reduce((sum, l) => sum + l.names, 0),
  );

  interface TopoNode {
    id: string;
    kind: "proxy" | "tunnel" | "upstream" | "direct" | "block";
    label: string;
    sub: string;
    detail: string;
    color: string;
    running: boolean;
    badge?: string;
    x: number;
    y: number;
    w: number;
    h: number;
    proxyId?: string;
    tunnelId?: string;
  }

  interface TopoEdge {
    id: string;
    from: string;
    to: string;
    x1: number;
    y1: number;
    x2: number;
    y2: number;
    color: string;
    active: boolean;
    dashed?: boolean;
  }

  /** Collect every unique target referenced by a Proxy's routing table (rules + default). */
  function proxyTargets(p: (typeof store.proxies)[number]): string[] {
    const out = new Set<string>();
    const add = (t: string | string[]) => {
      for (const item of Array.isArray(t) ? t : [t]) out.add(item);
    };
    add(p.profile.routing.default);
    for (const r of p.profile.routing.rules) {
      if (!r.disabled) add(r.target);
    }
    if ((p.profile.block_lists?.length ?? 0) > 0) out.add("block");
    return [...out];
  }

  const graph = $derived.by(() => {
    const proxies = store.proxies;
    const tunnels = store.tunnels;

    const proxyX = 186;
    const proxyW = 224;
    const proxyH = 74;
    const proxyGap = 18;

    const rightX = 560;
    const rightW = 250;
    const rightH = 62;
    const rightGap = 14;

    const proxyNodes: TopoNode[] = proxies.map((p, idx) => {
      const running = proxyActive(p.snapshot.state);
      const status = proxyStatusOf(p.snapshot.state);
      const mode = proxyMode(p);
      const ports: string[] = [];
      if (p.profile.listeners.http_port > 0) ports.push(`:${p.profile.listeners.http_port}`);
      if (
        p.profile.listeners.socks_port > 0 &&
        p.profile.listeners.socks_port !== p.profile.listeners.http_port
      ) {
        ports.push(`:${p.profile.listeners.socks_port}`);
      }
      let pHits = 0;
      let pDown = 0;
      let pUp = 0;
      for (const c of Object.values(p.snapshot.profile_counters)) {
        pHits += c.hits;
        pDown += c.bytes_out;
        pUp += c.bytes_in;
      }
      const traffic = clientTraffic({ bytes_in: pUp, bytes_out: pDown });
      const listCount = p.profile.block_lists?.length ?? 0;
      return {
        id: `proxy:${p.profile.id}`,
        kind: "proxy",
        label: p.profile.name,
        sub: ports.length ? `${p.profile.listeners.bind} ${ports.join(" · ")}` : "No listener",
        detail: running
          ? `${pHits} hits · ↓${traffic.down} ↑${traffic.up}`
          : listCount > 0
            ? `${status.label} · ${listCount} blocklist${listCount === 1 ? "" : "s"}`
            : status.label,
        color: running ? "var(--ok)" : status.tone === "alert" ? "var(--alert)" : "var(--idle)",
        running,
        badge: mode,
        x: proxyX,
        y: 38 + idx * (proxyH + proxyGap),
        w: proxyW,
        h: proxyH,
        proxyId: p.profile.id,
      };
    });

    // Right-hand targets: all saved Tunnels, custom upstreams used by proxies, DIRECT, BLOCK.
    const rightMap = new Map<string, Omit<TopoNode, "x" | "y" | "w" | "h">>();

    for (const t of tunnels) {
      const running = isActive(t.snapshot.state);
      const st = statusOf(t.snapshot.state);
      const hops = t.profile.hops.length;
      const forwards = t.profile.port_forwards.filter((f) => f.enabled).length;
      rightMap.set(`tunnel:${t.profile.id}`, {
        id: `tunnel:${t.profile.id}`,
        kind: "tunnel",
        label: t.profile.name,
        sub: `${hops} ${hops === 1 ? "hop" : "hops"} · ${t.profile.engine === "OpenSsh" ? "OpenSSH" : "Rust SSH"}`,
        detail: running
          ? `${t.snapshot.stats.active_connections} conns · ${forwards} fwd${forwards === 1 ? "" : "s"}`
          : st.label,
        color: running ? "var(--ssh)" : st.tone === "alert" ? "var(--alert)" : "var(--idle)",
        running,
        badge: t.profile.start_mode === "linked" ? "Linked" : "Manual",
        tunnelId: t.profile.id,
      });
    }

    const edgeSpecs: { from: string; to: string; color: string; active: boolean; dashed?: boolean }[] = [];

    for (const p of proxies) {
      const pNodeId = `proxy:${p.profile.id}`;
      const pRunning = proxyActive(p.snapshot.state);
      const targets = proxyTargets(p);
      for (const target of targets) {
        if (target === "direct") {
          if (!rightMap.has("builtin:direct")) {
            rightMap.set("builtin:direct", {
              id: "builtin:direct",
              kind: "direct",
              label: "DIRECT",
              sub: "Internet / local network",
              detail: "Straight connection",
              color: "var(--ok)",
              running: true,
            });
          }
          edgeSpecs.push({ from: pNodeId, to: "builtin:direct", color: "var(--ok)", active: pRunning });
        } else if (target === "block") {
          if (!rightMap.has("builtin:block")) {
            rightMap.set("builtin:block", {
              id: "builtin:block",
              kind: "block",
              label: "BLOCKED",
              sub: "Refused by rule or blocklist",
              detail: totalBlockedDomains > 0 ? `${totalBlockedDomains.toLocaleString()} domains loaded` : "Drop connection",
              color: "var(--alert)",
              running: false,
            });
          }
          edgeSpecs.push({ from: pNodeId, to: "builtin:block", color: "var(--alert)", active: false, dashed: true });
        } else if (target.startsWith(TUNNEL_TARGET_PREFIX) || target.startsWith(FORWARD_TARGET_PREFIX)) {
          const tid = target.startsWith(TUNNEL_TARGET_PREFIX)
            ? target.slice(TUNNEL_TARGET_PREFIX.length)
            : target.slice(FORWARD_TARGET_PREFIX.length).split(":")[0] ?? "";
          const tId = `tunnel:${tid}`;
          if (rightMap.has(tId)) {
            edgeSpecs.push({ from: pNodeId, to: tId, color: "var(--ssh)", active: pRunning });
          }
        } else {
          const up = p.profile.profiles.find((u) => u.name === target);
          const upKey = `upstream:${p.profile.id}:${target}`;
          const color = targetColor(target, p.profile.profiles);
          if (!rightMap.has(upKey)) {
            const addr = up?.host ? `${up.host}${up.port ? `:${up.port}` : ""}` : up?.kind.type ?? "upstream";
            rightMap.set(upKey, {
              id: upKey,
              kind: "upstream",
              label: formatTargetLabel(target, allTunnels, p.profile.profiles),
              sub: addr,
              detail: `From ${p.profile.name}`,
              color,
              running: pRunning,
              proxyId: p.profile.id,
            });
          }
          edgeSpecs.push({ from: pNodeId, to: upKey, color, active: pRunning });
        }
      }
    }

    const rightRaw = [...rightMap.values()];
    const topPad = 38;
    const bottomPad = 24;
    const proxyStackH =
      proxyNodes.length > 0 ? proxyNodes.length * proxyH + (proxyNodes.length - 1) * proxyGap : 0;
    const rightStackH =
      rightRaw.length > 0 ? rightRaw.length * rightH + (rightRaw.length - 1) * rightGap : 0;
    const contentBottom = Math.max(210, topPad + Math.max(proxyStackH, rightStackH) + bottomPad);
    const usableH = contentBottom - topPad - bottomPad;
    const proxyStartY = topPad + Math.round((usableH - proxyStackH) / 2);
    const rightStartY = topPad + Math.round((usableH - rightStackH) / 2);

    proxyNodes.forEach((node, idx) => {
      node.y = proxyStartY + idx * (proxyH + proxyGap);
    });

    const rightNodes: TopoNode[] = rightRaw.map((spec, idx) => ({
      ...spec,
      x: rightX,
      y: rightStartY + idx * (rightH + rightGap),
      w: rightW,
      h: rightH,
    }));

    const byId = new Map<string, TopoNode>([...proxyNodes, ...rightNodes].map((n) => [n.id, n]));

    const appsNode = {
      id: "apps",
      x: 16,
      y: topPad + Math.round((usableH - 82) / 2),
      w: 112,
      h: 82,
    };

    const edges: TopoEdge[] = [];
    for (const p of proxyNodes) {
      edges.push({
        id: `apps->${p.id}`,
        from: "apps",
        to: p.id,
        x1: appsNode.x + appsNode.w,
        y1: appsNode.y + appsNode.h / 2,
        x2: p.x,
        y2: p.y + p.h / 2,
        color: p.running ? "var(--accent)" : "var(--idle)",
        active: p.running,
      });
    }

    const seenEdges = new Set<string>();
    for (const spec of edgeSpecs) {
      const key = `${spec.from}->${spec.to}`;
      if (seenEdges.has(key)) continue;
      seenEdges.add(key);
      const a = byId.get(spec.from);
      const b = byId.get(spec.to);
      if (!a || !b) continue;
      edges.push({
        id: key,
        from: spec.from,
        to: spec.to,
        x1: a.x + a.w,
        y1: a.y + a.h / 2,
        x2: b.x,
        y2: b.y + b.h / 2,
        color: spec.color,
        active: spec.active,
        dashed: spec.dashed,
      });
    }

    return { appsNode, proxyNodes, rightNodes, edges, height: contentBottom };
  });

  const connectedToHover = $derived.by(() => {
    if (!hoveredNode) return null;
    const set = new Set<string>([hoveredNode]);
    for (const e of graph.edges) {
      if (e.from === hoveredNode || e.to === hoveredNode) {
        set.add(e.from);
        set.add(e.to);
      }
    }
    return set;
  });

  const isDimNode = (id: string) => connectedToHover !== null && !connectedToHover.has(id);
  const isDimEdge = (e: TopoEdge) => hoveredNode !== null && e.from !== hoveredNode && e.to !== hoveredNode;

  function openNode(node: TopoNode) {
    if (node.proxyId) store.selectProxy(node.proxyId);
    else if (node.tunnelId) store.selectTunnel(node.tunnelId);
  }

  function curve(e: TopoEdge): string {
    const mx = (e.x1 + e.x2) / 2;
    return `M${e.x1},${e.y1} C${mx},${e.y1} ${mx},${e.y2} ${e.x2},${e.y2}`;
  }

  function clipLabel(text: string, max: number): string {
    return text.length > max ? `${text.slice(0, max - 1)}…` : text;
  }
  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
</script>

<div class="editor-header">
  <header class="header-bar">
    <div class="overview-title">
      <Icon name="topology" size={18} />
      <h1>Network Overview</h1>
      <span class="pill {anyRunning ? 'ok' : 'idle'}">
        <span class="status-dot {anyRunning ? 'ok' : 'idle'}" aria-hidden="true"></span>
        {anyRunning
          ? `${plural(runningProxies.length, "Proxy", "Proxies")} · ${plural(runningTunnels.length, "Tunnel", "Tunnels")} active`
          : "All stopped"}
      </span>
    </div>

    <div class="header-actions">
      <button type="button" onclick={onNewProxy}>
        <Icon name="plus" size={13} />
        New Proxy
      </button>
      <button type="button" onclick={() => store.newTunnel()}>
        <Icon name="plus" size={13} />
        New Tunnel
      </button>
      {#if anyRunning}
        <button type="button" class="danger" onclick={() => void store.stopAllV2()}>
          <Icon name="stop" size={11} />
          Stop All
        </button>
      {:else if store.proxies.length > 0 || store.tunnels.length > 0}
        <button type="button" class="primary" onclick={() => void store.startAllV2()}>
          <Icon name="play" size={11} />
          Start All
        </button>
      {/if}
    </div>
  </header>
</div>

<main class="content">
  <div class="overview-body">
    <div class="kpi-grid">
      <div class="stat-card">
        <span class="stat-head">Services</span>
        <strong class="stat-val num">
          {runningProxies.length}/{store.proxies.length} {store.proxies.length === 1 ? "Proxy" : "Proxies"} · {runningTunnels.length}/{store.tunnels.length} {store.tunnels.length === 1 ? "Tunnel" : "Tunnels"}
        </strong>
        <span class="stat-sub muted">Click any node below to configure</span>
      </div>
      <div class="stat-card spark-card">
        <span class="stat-head">Aggregate Throughput</span>
        <TrafficSparkline samples={aggregateRates} width={120} height={28} fluid label="Aggregate throughput" />
      </div>
      <div class="stat-card">
        <span class="stat-head">Session Traffic</span>
        <strong class="stat-val num">{totals.activeConns} active · {totals.hits.toLocaleString()} hits</strong>
        <span class="stat-sub muted num">↓ {formatBytes(totals.downBytes)} · ↑ {formatBytes(totals.upBytes)}</span>
      </div>
      <div class="stat-card">
        <span class="stat-head">Blocklist Shield</span>
        <strong class="stat-val num">{totalBlockedDomains > 0 ? totalBlockedDomains.toLocaleString() : "Off"}</strong>
        <span class="stat-sub muted">
          {totalBlockedDomains > 0 ? "blocked domains loaded in memory" : "Enable on any Proxy's Filter tab"}
        </span>
      </div>
    </div>

    <section class="card">
      <div class="card-head">
        <h2>
          Live Traffic Topology
          <small class="muted">hover any node to spotlight paths · click a Proxy or Tunnel to open it</small>
        </h2>
        <div class="legend">
          <span><span class="swatch" style:background="var(--accent)"></span>Listener</span>
          <span><span class="swatch" style:background="var(--ssh)"></span>SSH Tunnel</span>
          <span><span class="swatch" style:background="var(--ok)"></span>Direct</span>
          <span><span class="swatch" style:background="var(--alert)"></span>Blocked</span>
        </div>
      </div>

      {#if store.proxies.length === 0 && store.tunnels.length === 0}
        <div class="empty-state">
          <Icon name="topology" size={32} />
          <h2>Your topology map is empty</h2>
          <p class="muted">Create a Proxy or SSH Tunnel to visualize live routing paths and traffic flow.</p>
          <div class="button-row">
            <button type="button" class="primary" onclick={onNewProxy}>+ New Proxy</button>
            <button type="button" onclick={() => store.newTunnel()}>+ New Tunnel</button>
          </div>
        </div>
      {:else}
        <div class="diagram-surface">
          <svg
            class="topo-svg"
            viewBox={`0 0 830 ${graph.height}`}
            role="img"
            aria-label="Live network topology of Proxies, Tunnels, and routing targets"
          >
            <text x="72" y="20" text-anchor="middle" class="col-label">LOCAL APPS</text>
            <text x="298" y="20" text-anchor="middle" class="col-label">PROXIES</text>
            <text x="685" y="20" text-anchor="middle" class="col-label">TARGETS &amp; TUNNELS</text>

            {#each graph.edges as edge (edge.id)}
              <path
                d={curve(edge)}
                fill="none"
                stroke={edge.color}
                stroke-width={hoveredNode && !isDimEdge(edge) ? 2.8 : edge.active ? 2 : 1.4}
                stroke-dasharray={edge.dashed ? "4 4" : undefined}
                class:flow-anim={edge.active && !edge.dashed}
                class:dim={isDimEdge(edge)}
                opacity={edge.active ? 0.9 : 0.45}
              />
            {/each}

            <!-- Local Apps node -->
            <g
              class="topo-node"
              class:dim={isDimNode("apps")}
              role="presentation"
              onpointerenter={() => (hoveredNode = "apps")}
              onpointerleave={() => (hoveredNode = null)}
            >
              <rect
                x={graph.appsNode.x}
                y={graph.appsNode.y}
                width={graph.appsNode.w}
                height={graph.appsNode.h}
                rx="10"
                fill="var(--surface)"
                stroke="var(--border-strong)"
                stroke-width="1.4"
              />
              <text x={graph.appsNode.x + graph.appsNode.w / 2} y={graph.appsNode.y + 34} text-anchor="middle" class="node-title">
                Your Apps
              </text>
              <text x={graph.appsNode.x + graph.appsNode.w / 2} y={graph.appsNode.y + 52} text-anchor="middle" class="node-sub">
                Browser · CLI
              </text>
              <text x={graph.appsNode.x + graph.appsNode.w / 2} y={graph.appsNode.y + 66} text-anchor="middle" class="node-sub">
                HTTP / SOCKS
              </text>
            </g>

            <!-- Proxy nodes -->
            {#each graph.proxyNodes as node (node.id)}
              <g
                class="topo-node clickable"
                class:dim={isDimNode(node.id)}
                role="button"
                tabindex="0"
                aria-label={`Open Proxy ${node.label}`}
                onclick={() => openNode(node)}
                onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), openNode(node))}
                onpointerenter={() => (hoveredNode = node.id)}
                onpointerleave={() => (hoveredNode = null)}
              >
                <rect
                  x={node.x}
                  y={node.y}
                  width={node.w}
                  height={node.h}
                  rx="10"
                  fill="var(--surface)"
                  stroke={node.running ? "var(--accent)" : "var(--border-strong)"}
                  stroke-width={node.running ? 1.8 : 1.3}
                />
                <circle cx={node.x + 16} cy={node.y + 20} r="4.5" fill={node.color} />
                <text x={node.x + 28} y={node.y + 24} class="node-title">{clipLabel(node.label, 16)}</text>
                {#if node.badge}
                  <text x={node.x + node.w - 10} y={node.y + 23} text-anchor="end" class="node-badge">
                    {node.badge}
                  </text>
                {/if}
                <text x={node.x + 14} y={node.y + 44} class="node-mono">{clipLabel(node.sub, 28)}</text>
                <text x={node.x + 14} y={node.y + 61} class="node-sub">{clipLabel(node.detail, 32)}</text>
              </g>
            {/each}

            <!-- Right-hand target / tunnel nodes -->
            {#snippet rightNodeContent(node: TopoNode)}
              <rect
                x={node.x}
                y={node.y}
                width={node.w}
                height={node.h}
                rx="10"
                fill="var(--surface)"
                stroke={node.color}
                stroke-width={node.running ? 1.7 : 1.3}
              />
              <circle cx={node.x + 16} cy={node.y + 20} r="4.5" fill={node.color} />
              <text x={node.x + 28} y={node.y + 24} class="node-title">{clipLabel(node.label, 20)}</text>
              {#if node.badge}
                <text x={node.x + node.w - 10} y={node.y + 23} text-anchor="end" class="node-badge">
                  {node.badge}
                </text>
              {/if}
              <text x={node.x + 14} y={node.y + 42} class="node-mono">{clipLabel(node.sub, 32)}</text>
              <text x={node.x + 14} y={node.y + 55} class="node-sub">{clipLabel(node.detail, 34)}</text>
            {/snippet}
            {#each graph.rightNodes as node (node.id)}
              {@const clickable = Boolean(node.proxyId || node.tunnelId)}
              {#if clickable}
                <g
                  class="topo-node clickable"
                  class:dim={isDimNode(node.id)}
                  role="button"
                  tabindex="0"
                  aria-label={`Open ${node.label}`}
                  onclick={() => openNode(node)}
                  onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), openNode(node))}
                  onpointerenter={() => (hoveredNode = node.id)}
                  onpointerleave={() => (hoveredNode = null)}
                >
                  {@render rightNodeContent(node)}
                </g>
              {:else}
                <g
                  class="topo-node"
                  class:dim={isDimNode(node.id)}
                  role="presentation"
                  onpointerenter={() => (hoveredNode = node.id)}
                  onpointerleave={() => (hoveredNode = null)}
                >
                  {@render rightNodeContent(node)}
                </g>
              {/if}
            {/each}
          </svg>
        </div>
      {/if}
    </section>

    {#if store.proxies.length > 0 || store.tunnels.length > 0}
      <div class="quick-grid">
        <section class="card">
          <div class="card-head">
            <h2>Proxies <small class="muted">{store.proxies.length}</small></h2>
            <button type="button" onclick={onNewProxy}>+ New</button>
          </div>
          {#if store.proxies.length === 0}
            <p class="muted">No proxies saved yet.</p>
          {:else}
            <ul class="quick-list">
              {#each store.proxies as p (p.profile.id)}
                {@const st = proxyStatusOf(p.snapshot.state)}
                <li>
                  <button type="button" class="quick-row" onclick={() => store.selectProxy(p.profile.id)}>
                    <span class="status-dot {st.tone}" aria-hidden="true"></span>
                    <span class="quick-name">{p.profile.name}</span>
                    <span class="pill idle">{proxyMode(p)}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </section>

        <section class="card">
          <div class="card-head">
            <h2>SSH Tunnels <small class="muted">{store.tunnels.length}</small></h2>
            <button type="button" onclick={() => store.newTunnel()}>+ New</button>
          </div>
          {#if store.tunnels.length === 0}
            <p class="muted">No tunnels saved yet.</p>
          {:else}
            <ul class="quick-list">
              {#each store.tunnels as t (t.profile.id)}
                {@const st = statusOf(t.snapshot.state)}
                <li>
                  <button type="button" class="quick-row" onclick={() => store.selectTunnel(t.profile.id)}>
                    <span class="status-dot {st.tone === 'ok' ? 'ssh' : st.tone}" aria-hidden="true"></span>
                    <span class="quick-name">{t.profile.name}</span>
                    <span class="pill idle num">{t.profile.hops.length} {t.profile.hops.length === 1 ? "hop" : "hops"}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
        </section>
      </div>
    {/if}
  </div>
</main>

<style>
  .overview-title {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .overview-title h1 {
    margin: 0;
    font-size: 16px;
  }
  .overview-body {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(175px, 1fr));
    gap: 10px;
  }
  @media (max-width: 1040px) {
    .kpi-grid {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .stat-card {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    padding: 12px 14px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 10px;
  }
  .spark-card {
    gap: 6px;
  }
  .stat-head {
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--subtle);
  }
  .stat-val {
    font-size: 15px;
    letter-spacing: -0.01em;
  }
  .stat-sub {
    font-size: 11.5px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    font-size: 11.5px;
    color: var(--muted);
  }
  .legend > span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .topo-svg {
    display: block;
    width: 100%;
    height: auto;
    min-width: 680px;
  }
  .col-label {
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.08em;
    fill: var(--subtle);
  }
  .node-title {
    font-size: 13px;
    font-weight: 700;
    fill: var(--text);
  }
  .node-badge {
    font-size: 10px;
    font-weight: 600;
    fill: var(--muted);
  }
  .node-mono {
    font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    font-size: 11px;
    fill: var(--muted);
  }
  .node-sub {
    font-size: 10.5px;
    fill: var(--subtle);
  }
  .topo-node,
  path {
    transition: opacity 0.15s ease;
  }
  .topo-node.clickable {
    cursor: pointer;
  }
  .dim {
    opacity: 0.22;
  }
  .quick-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 12px;
  }
  .quick-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .quick-row {
    width: 100%;
    justify-content: flex-start;
    background: var(--inset);
    border-color: var(--border);
    padding: 6px 10px;
  }
  .quick-name {
    flex: 1;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
