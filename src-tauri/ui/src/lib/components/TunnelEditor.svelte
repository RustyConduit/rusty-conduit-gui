<script lang="ts" module>
  import type {
    SessionProfile,
    ChainEditorView,
    Tunnel,
    TunnelView,
  } from "../types";
  import type { FieldErrors } from "../validate";

  /** Shows a Tunnel in the session shape the shared SSH tabs edit. */
  export function tunnelAsSession(tunnel: Tunnel): SessionProfile {
    return {
      id: tunnel.id,
      name: tunnel.name,
      autostart: typeof tunnel.start_mode === "object" && tunnel.start_mode.manual.autostart,
      enabled: tunnel.enabled,
      engine: tunnel.engine,
      hops: tunnel.hops,
      forward: tunnel.forward,
      reverse: tunnel.reverse,
      port_forwards: tunnel.port_forwards,
      mitm: tunnel.mitm,
      tunnel: tunnel.keepalive,
      logging: tunnel.logging,
      openssh: tunnel.openssh,
    };
  }

  /** Writes the SSH fields of an edited session-shaped Tunnel back into the Tunnel. */
  export function sessionIntoTunnel(tunnel: Tunnel, edited: SessionProfile): Tunnel {
    return {
      ...tunnel,
      name: edited.name,
      enabled: edited.enabled,
      engine: edited.engine,
      hops: edited.hops,
      forward: edited.forward,
      reverse: edited.reverse,
      port_forwards: edited.port_forwards,
      mitm: edited.mitm,
      keepalive: edited.tunnel,
      logging: edited.logging,
      openssh: edited.openssh,
    };
  }

  /** Tunnel validation names keepalive fields `keepalive.*`; the shared tabs read `tunnel.*`. */
  export function tunnelErrorsForTabs(errors: FieldErrors): FieldErrors {
    return Object.fromEntries(
      Object.entries(errors).map(([field, message]) => [
        field.startsWith("keepalive.") ? `tunnel.${field.slice("keepalive.".length)}` : field,
        message,
      ]),
    );
  }

  /** A saved Tunnel with its runtime, in the session view shape. */
  export function tunnelAsSessionView(view: TunnelView): ChainEditorView {
    const { snapshot } = view;
    return {
      profile: tunnelAsSession(view.profile),
      runtime: {
        id: snapshot.id,
        name: snapshot.name,
        enabled: snapshot.enabled,
        state: snapshot.state,
        stats: snapshot.stats,
        listeners: snapshot.listeners,
        remote_listeners: snapshot.remote_listeners,
        port_forwards: snapshot.port_forwards,
      },
    };
  }
</script>

<script lang="ts">
  import { tick } from "svelte";
  import { NIL_UUID, hopTitle } from "../chain";
  import { formatBytes, formatUptime, isActive, stateReason, statusOf } from "../format";
  import { sameItems } from "../routingRows";
  import { opensshCheck, type Fallback } from "../opensshCheck.svelte";
  import { NEW_SESSION_ID, store } from "../stores.svelte";
  import type { HopEntry, TunnelStartMode } from "../types";
  import EngineCheck from "./EngineCheck.svelte";
  import FiltersTab from "./FiltersTab.svelte";
  import ForwardProxyTab from "./ForwardProxyTab.svelte";
  import HopEditor from "./HopEditor.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import JumpChainBuilder, { provideChainEditor, type ChainEditor } from "./JumpChainBuilder.svelte";
  import KeepaliveTab from "./KeepaliveTab.svelte";
  import LoggingAdvancedTab from "./LoggingAdvancedTab.svelte";
  import MitmTab from "./MitmTab.svelte";
  import OpensshFallbackDialog from "./OpensshFallbackDialog.svelte";
  import PortForwardsTab from "./PortForwardsTab.svelte";
  import ReverseProxyTab from "./ReverseProxyTab.svelte";
  import SocksBlockWebCard from "./SocksBlockWebCard.svelte";
  import TrafficSparkline from "./TrafficSparkline.svelte";

  type TabId = "connection" | "proxy" | "ports" | "filters" | "mitm" | "keepalive" | "advanced";

  const ALL_TABS: readonly { id: TabId; label: string; title: string; icon: IconName }[] = [
    { id: "connection", label: "Connection", title: "Connection & jump chain", icon: "tunnel" },
    { id: "proxy", label: "Proxy", title: "Forward & reverse (-R) proxy", icon: "listeners" },
    { id: "ports", label: "Ports", title: "Port forwards (-L / -R)", icon: "ports" },
    { id: "filters", label: "Filters", title: "Destination filters", icon: "shield" },
    { id: "mitm", label: "MITM", title: "HTTPS MITM (tunnel Forward listener only)", icon: "lock" },
    { id: "keepalive", label: "Keepalive", title: "Keepalive, reconnect & start mode", icon: "keepalive" },
    { id: "advanced", label: "Advanced", title: "Logging & advanced", icon: "sliders" },
  ];

  const uid = $props.id();
  const tunnel = $derived(store.tunnelDraft as Tunnel);
  const saved = $derived(store.selectedTunnel);
  const draft = $derived(tunnelAsSession(tunnel));
  const errors = $derived(tunnelErrorsForTabs(store.tunnelDraftErrors));
  const tabs = $derived(
    tunnel.forward.enabled ? ALL_TABS : ALL_TABS.filter((tab) => tab.id !== "mitm"),
  );

  /** The tab that shows a field's error, or `null` for the header (the name). */
  function tabForField(field: string): TabId | null {
    if (field === "hops" || field.startsWith("hop:") || field === "tunnel.ip_version") return "connection";
    if (field.startsWith("forward.") || field.startsWith("reverse.")) return "proxy";
    if (field === "listeners" || field.startsWith("forwards:")) return "ports";
    if (field.startsWith("filters.")) return "filters";
    if (field.startsWith("mitm.")) return tunnel.forward.enabled ? "mitm" : null;
    if (field.startsWith("tunnel.")) return "keepalive";
    if (field.startsWith("logging.") || field.startsWith("openssh.")) return "advanced";
    return null;
  }

  const errorCounts = $derived.by(() => {
    const counts: Partial<Record<TabId, number>> = {};
    for (const field of Object.keys(errors)) {
      const tab = tabForField(field);
      if (tab !== null) counts[tab] = (counts[tab] ?? 0) + 1;
    }
    return counts;
  });
  const savedView = $derived(saved ? tunnelAsSessionView(saved) : null);
  const runtime = $derived(saved?.snapshot ?? null);
  const status = $derived(runtime ? statusOf(runtime.state) : null);
  const active = $derived(runtime ? isActive(runtime.state) : false);
  /** Rearranging the port forwards changes nothing that runs, so it must not drop connections. */
  const orderOnly = $derived(
    !!saved &&
      sameItems(tunnel.port_forwards, saved.profile.port_forwards, (f) => f.id) &&
      JSON.stringify({ ...tunnel, port_forwards: [] }) === JSON.stringify({ ...saved.profile, port_forwards: [] }),
  );
  const restartOnSave = $derived(active && !orderOnly);
  const reason = $derived(runtime ? stateReason(runtime.state) : null);
  const isNew = $derived(store.selectedTunnelId === NEW_SESSION_ID);
  const canRun = $derived(!!saved && !store.tunnelDirty);
  const usedBy = $derived(saved?.used_by ?? []);
  const rates = $derived(saved ? store.tunnelRates(saved.profile.id) : []);
  const connected = $derived(runtime?.state.state === "connected");
  const pillTone = $derived(status ? (status.tone === "ok" ? "ssh" : status.tone) : "idle");

  let selectedHopId = $state<string | null>(null);
  let testing = $state(false);
  const selectedHop = $derived(
    draft.hops.find((hop) => hop.hop_id === selectedHopId) ?? draft.hops[0] ?? null,
  );
  const hop = $derived(selectedHop);
  const linkedHost = $derived(hop ? (store.hosts.find((h) => h.id === hop.host.id) ?? null) : null);

  async function testChain() {
    const id = saved?.profile.id;
    if (!id || testing) return;
    testing = true;
    try {
      await store.testTunnelChain(id);
    } finally {
      testing = false;
    }
  }

  const editor: ChainEditor = {
    get draft() {
      return draft;
    },
    get draftErrors() {
      return errors;
    },
    updateDraft(edit) {
      store.updateTunnelDraft((current) => sessionIntoTunnel(current, edit(tunnelAsSession(current))));
    },
    get selectedHop() {
      return selectedHop;
    },
    get selectedHopId() {
      return selectedHopId;
    },
    set selectedHopId(id) {
      selectedHopId = id;
    },
    get chainResult() {
      return store.tunnelChainResult;
    },
    testSelected: testChain,
    get selected() {
      return savedView;
    },
    get startMode() {
      return tunnel.start_mode;
    },
    setStartMode(start_mode: TunnelStartMode) {
      store.updateTunnelDraft((t) => ({ ...t, start_mode }));
    },
    isTunnel: true,
  };
  provideChainEditor(editor);

  const startModeLabel = $derived(
    tunnel.start_mode === "linked"
      ? "Linked"
      : tunnel.start_mode.manual.autostart
        ? "Auto"
        : "Manual",
  );

  let activeTab = $state<TabId>(
    store.selectedTunnelId === NEW_SESSION_ID
      ? "connection"
      : (ALL_TABS.find((tab) => tab.id === store.lastTunnelTab)?.id ?? "connection"),
  );
  let tabButtons = $state<Partial<Record<TabId, HTMLButtonElement>>>({});
  const tabId = (id: TabId) => `${uid}-tab-${id}`;
  const panelId = (id: TabId) => `${uid}-panel-${id}`;
  function pickTab(id: TabId) {
    activeTab = id;
    store.lastTunnelTab = id;
  }

  $effect(() => {
    if (!tunnel.forward.enabled && activeTab === "mitm") {
      activeTab = "proxy";
    }
  });

  async function focusTab(id: TabId) {
    pickTab(id);
    await tick();
    tabButtons[id]?.focus();
  }

  function onTabKeydown(event: KeyboardEvent, index: number) {
    const last = tabs.length - 1;
    const targets: Record<string, number> = {
      ArrowRight: index === last ? 0 : index + 1,
      ArrowLeft: index === 0 ? last : index - 1,
      Home: 0,
      End: last,
    };
    const target = targets[event.key];
    if (target === undefined) return;
    event.preventDefault();
    const next = tabs[target];
    if (next) void focusTab(next.id);
  }

  let fallback = $state<Fallback | null>(null);

  function setEngine(engine: Tunnel["engine"]) {
    store.updateTunnelDraft((t) => ({ ...t, engine }));
  }

  /** OpenSSH is checked as soon as it is chosen; an unusable program falls back to Rust SSH. */
  async function chooseEngine(engine: Tunnel["engine"]) {
    setEngine(engine);
    if (engine !== "OpenSsh") return;
    const id = store.selectedTunnelId;
    const bin = tunnel.openssh.ssh_bin.trim();
    await opensshCheck.run(bin);
    if (store.selectedTunnelId !== id || tunnel.engine !== "OpenSsh" || opensshCheck.bin !== bin) return;
    if (opensshCheck.info?.supported) return;
    setEngine("Russh");
    fallback = { bin, info: opensshCheck.info, error: opensshCheck.error };
  }

  function useOpenssh(bin: string) {
    store.updateTunnelDraft((t) => ({ ...t, engine: "OpenSsh", openssh: { ...t.openssh, ssh_bin: bin } }));
    fallback = null;
  }

  function editHop(id: string, edit: (hop: HopEntry) => HopEntry) {
    store.updateTunnelDraft((t) => ({ ...t, hops: t.hops.map((h) => (h.hop_id === id ? edit(h) : h)) }));
  }

  /** Links the hop to a host profile, or keeps its values inline when none is chosen. */
  function applyHost(target: HopEntry, id: string) {
    const host = store.hosts.find((h) => h.id === id);
    editHop(target.hop_id, (h) =>
      host ? { ...h, name: host.name, host } : { ...h, host: { ...h.host, id: NIL_UUID } },
    );
  }
</script>

<div class="editor-header">
  <header class="header-bar">
    <input
      class="title-input"
      aria-label="Tunnel name"
      placeholder="Tunnel name"
      value={tunnel.name}
      oninput={(e) => {
        const name = e.currentTarget.value;
        store.updateTunnelDraft((t) => ({ ...t, name }));
      }}
    />
    {#if status}
      <span class="pill {pillTone}" role="status">
        <span class="status-dot {pillTone}" aria-hidden="true"></span>
        {status.label}
      </span>
    {:else if isNew}
      <span class="pill idle">Not saved</span>
    {/if}
    {#if saved && !saved.profile.enabled}
      <span class="pill idle" title="Not included in Start All or autostart">Disabled</span>
    {/if}
    <span class="pill idle" title="Start mode">{startModeLabel}</span>
    <span class="pill idle">{tunnel.engine === "OpenSsh" ? "OpenSSH" : "Rust SSH"}</span>

    <div class="header-actions">
      <button
        disabled={!canRun || testing}
        title={store.tunnelDirty ? "Save your changes first" : undefined}
        onclick={testChain}
      >
        <Icon name="activity" size={14} />
        {testing ? "Testing…" : "Test Chain"}
      </button>
      {#if store.tunnelDirty}
        <button disabled={store.savingTunnel} onclick={() => store.discardTunnelDraft()}>Discard</button>
      {/if}
      <button
        disabled={!store.tunnelDirty || store.savingTunnel || !store.tunnelDraftValid}
        title={store.tunnelDirty && !store.tunnelDraftValid
          ? "Fix the highlighted fields first"
          : restartOnSave
            ? "Saves and restarts the tunnel so all changes take effect immediately"
            : undefined}
        onclick={() => store.saveTunnel(restartOnSave)}
      >
        <Icon name="save" size={13} />
        {store.savingTunnel ? "Saving…" : restartOnSave ? "Save & Restart" : "Save"}
      </button>
      {#if saved}
        <button onclick={() => store.openLogsFor(saved.profile.id)}>
          <Icon name="logs" size={13} />
          Logs
        </button>
        {#if active}
          <button onclick={() => store.restartTunnel(saved.profile.id)}>
            <Icon name="refresh" size={13} />
            Restart
          </button>
          <button class="danger" onclick={() => store.stopTunnel(saved.profile.id)}>
            <Icon name="stop" size={11} />
            Stop
          </button>
        {:else}
          <button
            class="primary"
            disabled={!canRun}
            title={store.tunnelDirty ? "Save your changes first" : undefined}
            onclick={() => store.startTunnel(saved.profile.id)}
          >
            <Icon name="play" size={11} />
            Start
          </button>
        {/if}
      {/if}
    </div>
  </header>

  <div class="telemetry-strip">
    {#if connected || rates.length > 1}
      <TrafficSparkline
        samples={rates}
        width={136}
        height={30}
        downColor="var(--ssh)"
        upColor="var(--accent)"
        label={`Throughput for ${tunnel.name}`}
      />
    {/if}

    <dl class="stats" aria-label="Live statistics">
      <div><dt>Conns</dt><dd>{runtime?.stats.active_connections ?? 0}</dd></div>
      <div><dt>In</dt><dd>{formatBytes(runtime?.stats.bytes_received ?? 0)}</dd></div>
      <div><dt>Out</dt><dd>{formatBytes(runtime?.stats.bytes_sent ?? 0)}</dd></div>
      <div><dt>Up</dt><dd>{formatUptime(runtime?.stats.uptime_secs ?? 0)}</dd></div>
    </dl>

    <div class="used-by-strip" aria-labelledby={`${uid}-used-by`}>
      <span id={`${uid}-used-by`} class="used-by-label">Used by</span>
      {#if usedBy.length === 0}
        <span class="muted used-by-empty">
          No Proxy routes through this tunnel yet.{tunnel.start_mode === "linked" ? " Runs while a Proxy holds it." : ""}
        </span>
      {:else}
        <ul class="used-by-list">
          {#each usedBy as ref (ref.id)}
            <li>
              <button type="button" class="used-by-chip" onclick={() => store.selectProxy(ref.id)}>
                <Icon name="routing" size={12} />
                {ref.name}
              </button>
            </li>
          {/each}
        </ul>
        {#if runtime && runtime.linked_holders > 0}
          <span class="pill ssh num">
            {runtime.linked_holders} holding
          </span>
        {/if}
      {/if}
    </div>
  </div>
</div>

<main class="content">
  <div class="session-editor">
    {#if reason}<p class="reason" role="alert">{reason}</p>{/if}
    {#if errors.name}<p class="field-error">{errors.name}</p>{/if}

    <div class="tab-list" role="tablist" aria-label="Tunnel settings">
      {#each tabs as tab, index (tab.id)}
        {@const count = errorCounts[tab.id] ?? 0}
        {@const meta =
          tab.id === "connection" && tunnel.hops.length > 0
            ? `${tunnel.hops.length}`
            : tab.id === "ports" && tunnel.port_forwards.length > 0
              ? `${tunnel.port_forwards.length}`
              : null}
        <button
          bind:this={tabButtons[tab.id]}
          type="button"
          class="tab ssh-tab"
          class:active={activeTab === tab.id}
          role="tab"
          id={tabId(tab.id)}
          aria-selected={activeTab === tab.id}
          aria-controls={panelId(tab.id)}
          tabindex={activeTab === tab.id ? 0 : -1}
          onclick={() => pickTab(tab.id)}
          onkeydown={(e) => onTabKeydown(e, index)}
          title={tab.title}
        >
          <Icon name={tab.icon} size={14} />
          {tab.label}
          {#if meta && count === 0}
            <span class="tab-count">{meta}</span>
          {/if}
          {#if count > 0}
            <span class="tab-badge" aria-hidden="true">{count}</span>
            <span class="sr-only">, {count} {count === 1 ? "error" : "errors"}</span>
          {/if}
        </button>
      {/each}
    </div>

    <div class="tab-panel" role="tabpanel" id={panelId("connection")} aria-labelledby={tabId("connection")} hidden={activeTab !== "connection"}>
      <div class="connection-layout">
        <aside class="route-column">
          <JumpChainBuilder />
          {#if errors.hops}<p class="field-error">{errors.hops}</p>{/if}

          <section class="route-settings" aria-labelledby={`${uid}-connection-heading`}>
            <h2 id={`${uid}-connection-heading`}>Connection</h2>
            <label class="field">
              IP version
              <select
                value={tunnel.keepalive.ip_version}
                onchange={(e) => {
                  const ip_version = e.currentTarget.value;
                  store.updateTunnelDraft((t) => ({ ...t, keepalive: { ...t.keepalive, ip_version } }));
                }}
              >
                <option value="4">IPv4</option>
                <option value="6">IPv6</option>
                <option value="auto">Auto</option>
              </select>
            </label>
            {#if errors["tunnel.ip_version"]}<p class="field-error">{errors["tunnel.ip_version"]}</p>{/if}
            <label class="field">
              Engine
              <select
                value={tunnel.engine}
                onchange={(e) => void chooseEngine(e.currentTarget.value as Tunnel["engine"])}
              >
                <option value="Russh">Built-in Rust SSH</option>
                <option value="OpenSsh">OpenSSH (system ssh)</option>
              </select>
            </label>
            {#if tunnel.engine === "OpenSsh"}
              <EngineCheck onChangeProgram={() => void focusTab("advanced")} />
            {/if}
          </section>
        </aside>

        <div class="hop-column">
          {#if hop}
            {#key hop.hop_id}
              <div class="hop-card">
                <div class="hop-head">
                  <div class="hop-head-title">
                    <h2>{hopTitle(hop)}</h2>
                  </div>
                  <label class="field-inline">
                    <span class="sr-only">Host profile for this hop</span>
                    <select value={linkedHost?.id ?? ""} onchange={(e) => applyHost(hop, e.currentTarget.value)}>
                      <option value="">Inline (no profile)</option>
                      {#each store.hosts as host (host.id)}
                        <option value={host.id}>{host.name} ({host.user}@{host.host}:{host.port})</option>
                      {/each}
                    </select>
                  </label>
                </div>
                <HopEditor
                  host={hop.host}
                  {hop}
                  locked={!!linkedHost}
                  {errors}
                  errorPrefix={`hop:${hop.hop_id}:`}
                  onHostChange={(edit) => editHop(hop.hop_id, (h) => ({ ...h, host: edit(h.host) }))}
                  onHopChange={(edit) => editHop(hop.hop_id, edit)}
                />
              </div>
            {/key}
          {:else}
            <div class="hop-card hop-empty">
              <p class="muted">Add a target to start building the route.</p>
            </div>
          {/if}
        </div>
      </div>
    </div>

    <div class="tab-panel" role="tabpanel" id={panelId("proxy")} aria-labelledby={tabId("proxy")} hidden={activeTab !== "proxy"}>
      {#key store.selectedTunnelId}
        <ForwardProxyTab />
      {/key}
      <ReverseProxyTab />
      <SocksBlockWebCard
        checked={tunnel.socks_block_web}
        onToggle={(socks_block_web) => store.updateTunnelDraft((t) => ({ ...t, socks_block_web }))}
      />
    </div>

    {#key store.selectedTunnelId}
      <div class="tab-panel" role="tabpanel" id={panelId("ports")} aria-labelledby={tabId("ports")} hidden={activeTab !== "ports"}>
        <PortForwardsTab />
      </div>

      <div class="tab-panel" role="tabpanel" id={panelId("filters")} aria-labelledby={tabId("filters")} hidden={activeTab !== "filters"}>
        <FiltersTab />
      </div>

      {#if tunnel.forward.enabled}
        <div class="tab-panel" role="tabpanel" id={panelId("mitm")} aria-labelledby={tabId("mitm")} hidden={activeTab !== "mitm"}>
          <p class="note">
            HTTPS MITM here applies only to this tunnel's own Forward listener, not to Proxies routing through this tunnel.
          </p>
          <MitmTab
            target={{
              mitm: tunnel.mitm,
              errors,
              set: (mitm) => store.updateTunnelDraft((t) => ({ ...t, mitm })),
            }}
          />
        </div>
      {/if}

      <div class="tab-panel" role="tabpanel" id={panelId("keepalive")} aria-labelledby={tabId("keepalive")} hidden={activeTab !== "keepalive"}>
        <KeepaliveTab />
      </div>

      <div class="tab-panel" role="tabpanel" id={panelId("advanced")} aria-labelledby={tabId("advanced")} hidden={activeTab !== "advanced"}>
        <LoggingAdvancedTab />
      </div>
    {/key}
  </div>
</main>

{#if fallback}
  <OpensshFallbackDialog {fallback} onUse={useOpenssh} onClose={() => (fallback = null)} />
{/if}

<style>
  .used-by-strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    margin-left: auto;
  }
  .used-by-label {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--subtle);
  }
  .used-by-empty {
    font-size: 11.5px;
  }
  .used-by-list {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .used-by-chip {
    min-height: 24px;
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--surface);
    border-color: var(--border);
    font-size: 11.5px;
  }
</style>
