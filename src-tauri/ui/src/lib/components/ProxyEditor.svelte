<script lang="ts" module>
  import type { StatusDisplay } from "../format";
  import type { ProxyState, ProxyView } from "../types";
  import { FORWARD_TARGET_PREFIX, TUNNEL_TARGET_PREFIX } from "../validate";

  /** How a Proxy's state shows in the sidebar and header. */
  export function proxyStatusOf(state: ProxyState): StatusDisplay {
    switch (state.state) {
      case "running":
        return { glyph: "●", label: "Running", tone: "ok" };
      case "starting":
        return { glyph: "◐", label: "Starting", tone: "busy" };
      case "reloading":
        return { glyph: "◐", label: "Reloading", tone: "busy" };
      case "stopping":
        return { glyph: "◐", label: "Stopping", tone: "busy" };
      case "locked":
        return { glyph: "!", label: "Vault locked", tone: "alert" };
      case "needs_attention":
        return { glyph: "!", label: "Needs attention", tone: "alert" };
      case "stopped":
        return { glyph: "○", label: "Stopped", tone: "idle" };
    }
  }

  /** True while the Proxy has listeners or is getting them, so it can be stopped. */
  export function proxyActive(state: ProxyState): boolean {
    return !["stopped", "locked", "needs_attention"].includes(state.state);
  }

  export type ProxyModeLabel = "Direct" | "Tunnel" | "Upstream" | "Auto Switch" | "Override" | "Block";

  /**
   * The sidebar's mode pill: `Override` while the tray forces a profile, `Auto Switch` when
   * rules pick the route, otherwise what the default sends traffic to.
   */
  export function proxyMode(view: ProxyView): ProxyModeLabel {
    const { profile, snapshot } = view;
    if (snapshot.state.state === "running" && snapshot.override_profile !== null) return "Override";
    const routing = profile.routing;
    const rules = routing.rules.length + (routing.http?.rules.length ?? 0) + (routing.socks?.rules.length ?? 0);
    if (rules > 0) return "Auto Switch";
    const target = Array.isArray(routing.default) ? routing.default[0] : routing.default;
    if (target === undefined || target === "direct") return "Direct";
    if (target === "block") return "Block";
    if (target.startsWith(TUNNEL_TARGET_PREFIX) || target.startsWith(FORWARD_TARGET_PREFIX)) return "Tunnel";
    const upstream = profile.profiles.find((p) => p.name === target);
    return upstream?.kind.type === "tunnel" ? "Tunnel" : "Upstream";
  }
</script>

<script lang="ts">
  import { tick } from "svelte";
  import {
    EMPTY_STASH,
    filterFor,
    filterMode,
    filterRules,
    withException,
    withFilter,
    withMode,
    type FilterStash,
    type ProxyFilterMode,
  } from "../blockLists";
  import { clientTraffic, proxyUrls } from "../format";
  import { formatTargetLabel, sameItems } from "../routingRows";
  import { NEW_SESSION_ID, store, type ProxyQuickAction } from "../stores.svelte";
  import type { Proxy, ProxyTrafficSnapshot } from "../types";
  import FilterEditor from "./FilterEditor.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import MitmTab from "./MitmTab.svelte";
  import ProfileTrafficBar from "./ProfileTrafficBar.svelte";
  import ProxyImportExportTab from "./ProxyImportExportTab.svelte";
  import ProxyListenersTab from "./ProxyListenersTab.svelte";
  import SocksBlockWebCard from "./SocksBlockWebCard.svelte";
  import ProxyLoggingTab from "./ProxyLoggingTab.svelte";
  import ProxyProfilesTab from "./ProxyProfilesTab.svelte";
  import ProxyRoutingTab from "./ProxyRoutingTab.svelte";
  import TrafficSparkline from "./TrafficSparkline.svelte";

  const TABS: readonly { label: string; title: string; icon: IconName }[] = [
    { label: "Routing", title: "Routing rules & Route Tester", icon: "routing" },
    { label: "Upstream servers", title: "Custom upstream HTTP/HTTPS/SOCKS servers", icon: "upstream" },
    { label: "Listeners", title: "Listeners & network", icon: "listeners" },
    { label: "Filter", title: "Global filter", icon: "shield" },
    { label: "MITM", title: "HTTPS MITM", icon: "lock" },
    { label: "Import / Export", title: "Import / Export & TOML", icon: "import-export" },
    { label: "General", title: "Logging & general", icon: "sliders" },
  ];
  const ROUTING_TAB = 0;
  const PROFILES_TAB = 1;
  const LISTENERS_TAB = 2;
  const FILTER_TAB = 3;
  const MITM_TAB = 4;
  const IMPORT_TAB = 5;
  const GENERAL_TAB = 6;

  /** The tab that shows a field's error. */
  function tabForField(field: string): number {
    if (field.startsWith("routing.")) return ROUTING_TAB;
    if (field.startsWith("profiles:")) return PROFILES_TAB;
    if (field.startsWith("listeners.") || field.startsWith("network.")) return LISTENERS_TAB;
    if (field.startsWith("filter.")) return FILTER_TAB;
    if (field.startsWith("mitm.")) return MITM_TAB;
    return GENERAL_TAB;
  }

  const uid = $props.id();
  const draft = $derived(store.proxyDraft);
  const saved = $derived(store.selectedProxy);
  const snapshot = $derived(saved?.snapshot ?? null);
  const status = $derived(snapshot ? proxyStatusOf(snapshot.state) : null);
  const active = $derived(snapshot ? proxyActive(snapshot.state) : false);
  /** Rearranging the upstream servers changes nothing that runs, so it must not drop connections. */
  const orderOnly = $derived(
    !!saved &&
      !!draft &&
      sameItems(draft.profiles, saved.profile.profiles, (p) => p.name) &&
      JSON.stringify({ ...draft, profiles: [] }) === JSON.stringify({ ...saved.profile, profiles: [] }),
  );
  const restartOnSave = $derived(active && !orderOnly);
  const running = $derived(snapshot?.state.state === "running" ? snapshot.state : null);
  const isNew = $derived(store.selectedProxyId === NEW_SESSION_ID);
  const errors = $derived(store.proxyDraftErrors);
  const errorCounts = $derived.by(() => {
    const counts = TABS.map(() => 0);
    for (const field of Object.keys(errors)) {
      const tab = tabForField(field);
      counts[tab] = (counts[tab] ?? 0) + 1;
    }
    return counts;
  });
  const reason = $derived(snapshot?.state.state === "needs_attention" ? snapshot.state.reason : null);
  const saveNote = $derived(
    saved && store.proxySaveNote?.proxyId === saved.profile.id ? store.proxySaveNote : null,
  );
  const restartRequired = $derived(!!snapshot && (snapshot.restart_required || !!running?.restart_required));
  /** News for a few seconds after a save, once the Proxy runs with everything that was saved. */
  const changesApplied = $derived(
    running !== null &&
      !restartRequired &&
      !store.savingProxy &&
      !store.proxyDirty &&
      !!saveNote?.applied &&
      !saveNote.reloadError,
  );
  $effect(() => {
    const note = saveNote;
    if (!note?.applied) return;
    // A new edit ends it for good, so that Discard does not bring it back.
    if (store.proxyDirty) return store.expireSaveNote(note);
    if (!changesApplied) return;
    const timer = setTimeout(() => store.expireSaveNote(note), 5000);
    return () => clearTimeout(timer);
  });
  const overrideProfile = $derived(running?.override_profile ?? null);
  const tunnels = $derived(store.tunnels.map((t) => t.profile));
  const profileCounters = $derived(Object.entries(snapshot?.profile_counters ?? {}));
  const totals = $derived(
    profileCounters.reduce<ProxyTrafficSnapshot>(
      (sum, [, c]) => ({
        active: sum.active + c.active,
        bytes_in: sum.bytes_in + c.bytes_in,
        bytes_out: sum.bytes_out + c.bytes_out,
        hits: sum.hits + c.hits,
      }),
      { active: 0, bytes_in: 0, bytes_out: 0, hits: 0 },
    ),
  );

  const traffic = $derived(clientTraffic(totals));
  const rates = $derived(saved ? store.proxyRates(saved.profile.id) : []);
  const listenerUrls = $derived((snapshot?.listeners ?? []).flatMap(proxyUrls));
  let copiedUrl = $state<string | null>(null);

  async function copyListener(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      copiedUrl = url;
      setTimeout(() => {
        if (copiedUrl === url) copiedUrl = null;
      }, 1400);
    } catch {
      store.clipboardUrl = url;
    }
  }

  let activeTab = $state(store.selectedProxyId === NEW_SESSION_ID ? ROUTING_TAB : store.lastProxyTab);
  let tabButtons = $state<HTMLButtonElement[]>([]);
  const tabId = (index: number) => `${uid}-tab-${index}`;
  const panelId = (index: number) => `${uid}-panel-${index}`;
  function pickTab(index: number) {
    activeTab = index;
    store.lastProxyTab = index;
  }

  async function focusTab(index: number) {
    pickTab(index);
    await tick();
    tabButtons[index]?.focus();
  }

  function onTabKeydown(event: KeyboardEvent, index: number) {
    const last = TABS.length - 1;
    const targets: Record<string, number> = {
      ArrowRight: index === last ? 0 : index + 1,
      ArrowLeft: index === 0 ? last : index - 1,
      Home: 0,
      End: last,
    };
    const target = targets[event.key];
    if (target === undefined) return;
    event.preventDefault();
    void focusTab(target);
  }

  // Quick actions from the Log drawer, and the header's Test Route shortcut.
  let quickAction = $state.raw<ProxyQuickAction | null>(null);
  let localNonce = -1;

  $effect(() => {
    if (!store.proxyQuickAction) return;
    const taken = store.takeProxyQuickAction(store.selectedProxyId);
    if (!taken) return;
    activeTab = ROUTING_TAB;
    quickAction = taken;
  });

  function openRouteTester() {
    const id = store.selectedProxyId;
    if (id === null) return;
    activeTab = ROUTING_TAB;
    localNonce -= 1;
    quickAction = { kind: "test_route", proxyId: id, host: "", inbound: "http", nonce: localNonce };
  }

  /** What a mode switch cleared; see `withMode`. This editor is recreated for each Proxy. */
  let filterStash: FilterStash = EMPTY_STASH;

  function setFilterMode(mode: ProxyFilterMode) {
    store.updateProxyDraft((p) => {
      const next = withMode({ filter: p.filter, lists: p.block_lists ?? [] }, mode, filterStash);
      filterStash = next.stash;
      return withFilter(p, next);
    });
  }

  function setRules(allow: string[], block: string[]) {
    store.updateProxyDraft((p) => {
      const lists = p.block_lists ?? [];
      return withFilter(p, { filter: filterFor(filterMode(p.filter, lists), allow, block), lists });
    });
  }

  const blockedFor = $derived(saved?.profile.block_lists?.length ? saved.profile.id : null);
  const isRunning = $derived(running !== null);

  /** Adds an exception for a blocked site. Returns false when it was there already. */
  function allowSite(host: string, includeSubdomains: boolean): boolean {
    let added = false;
    store.updateProxyDraft((p) => {
      const current = { filter: p.filter, lists: p.block_lists ?? [] };
      const next = withException(current, host, includeSubdomains, filterStash);
      added = filterRules(next.filter).allow.length > filterRules(p.filter).allow.length;
      filterStash = next.stash;
      return withFilter(p, next);
    });
    return added;
  }

  function setBlockLists(lists: string[]) {
    store.updateProxyDraft((p) => {
      // Stored as Blocklist from now on, so removing the last list does not turn the filter off.
      const { allow, block } = filterRules(p.filter);
      return withFilter(p, { filter: filterFor(filterMode(p.filter, p.block_lists ?? []), allow, block), lists });
    });
  }
</script>

{#if draft}
  {@const proxy = draft as Proxy}
  {@const rules = filterRules(proxy.filter)}
  {@const chosenLists = proxy.block_lists ?? []}
  <div class="editor-header">
    <header class="header-bar">
      <input
        class="title-input"
        aria-label="Proxy name"
        placeholder="Proxy name"
        value={proxy.name}
        oninput={(e) => {
          const name = e.currentTarget.value;
          store.updateProxyDraft((p) => ({ ...p, name }));
        }}
      />
      {#if status}
        <span class="pill {status.tone}" role="status">
          <span class="status-dot {status.tone}" aria-hidden="true"></span>
          {status.label}
        </span>
      {:else if isNew}
        <span class="pill idle">Not saved</span>
      {/if}
      <span class="sr-only" role="status">{changesApplied ? "Saved and applied" : ""}</span>
      {#if overrideProfile !== null && saved}
        <span class="pill busy" title="Set from the tray; rules are bypassed">
          Override: {formatTargetLabel(overrideProfile, tunnels, proxy.profiles)}
          <button
            type="button"
            class="link-button"
            aria-label="Clear the override and use Auto Switch"
            onclick={() => store.setProxyOverride(saved.profile.id, null)}
          >×</button>
        </span>
      {/if}
      {#if saved && !saved.profile.enabled}
        <span class="pill idle" title="Not included in Start All or autostart">Disabled</span>
      {/if}

      <div class="header-actions">
        <button onclick={openRouteTester}>
          <Icon name="compass" size={14} />
          Test Route
        </button>
        {#if store.proxyDirty}
          <button disabled={store.savingProxy} onclick={() => store.discardProxyDraft()}>Discard</button>
        {/if}
        <button
          class:applied={changesApplied}
          disabled={!store.proxyDirty || store.savingProxy || !store.proxyDraftValid}
          title={store.proxyDirty && !store.proxyDraftValid
            ? "Fix the highlighted fields first"
            : restartOnSave
              ? "Saves and restarts the proxy so all changes take effect immediately"
              : undefined}
          onclick={() => store.saveProxy(restartOnSave)}
        >
          <Icon name={changesApplied ? "check" : "save"} size={13} />
          {store.savingProxy ? "Saving…" : changesApplied ? "Saved" : restartOnSave ? "Save & Restart" : "Save"}
        </button>
        {#if saved}
          <button onclick={() => store.openLogsFor(saved.profile.id)}>
            <Icon name="logs" size={13} />
            Logs
          </button>
          {#if active}
            <button onclick={() => store.restartProxy(saved.profile.id)}>
              <Icon name="refresh" size={13} />
              Restart
            </button>
            <button class="danger" onclick={() => store.stopProxy(saved.profile.id)}>
              <Icon name="stop" size={11} />
              Stop
            </button>
          {:else}
            <button
              class="primary"
              disabled={store.proxyDirty}
              title={store.proxyDirty ? "Save your changes first" : undefined}
              onclick={() => store.startProxy(saved.profile.id)}
            >
              <Icon name="play" size={11} />
              Start
            </button>
          {/if}
        {/if}
      </div>
    </header>

    <div class="telemetry-strip">
      {#if isRunning || rates.length > 1}
        <TrafficSparkline samples={rates} width={144} height={30} label={`Throughput for ${proxy.name}`} />
      {/if}

      <dl class="stats" aria-label="Live counters">
        <div><dt>Active</dt><dd>{totals.active}</dd></div>
        <div><dt>Hits</dt><dd>{totals.hits.toLocaleString()}</dd></div>
        <div><dt>In</dt><dd>{traffic.down}</dd></div>
        <div><dt>Out</dt><dd>{traffic.up}</dd></div>
      </dl>

      {#if profileCounters.length > 0 && snapshot}
        <ProfileTrafficBar counters={snapshot.profile_counters} {tunnels} profiles={proxy.profiles} />
      {/if}

      {#if listenerUrls.length > 0}
        <div class="listener-chips" aria-label="Listening addresses">
          {#each listenerUrls as item (item.url)}
            <button
              type="button"
              class="port-chip"
              title={`Copy ${item.url}`}
              onclick={() => void copyListener(item.url)}
            >
              <span class="proto">{item.label}</span>
              <code>{copiedUrl === item.url ? "Copied" : item.url.replace(/^[a-z0-9]+:\/\//, "")}</code>
              <Icon name={copiedUrl === item.url ? "check" : "copy"} size={12} />
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <main class="content">
    <div class="session-editor">
      {#if restartRequired && saved}
        <div class="banner warn" role="alert">
          <span>Some saved changes (such as listeners) only apply after a restart.</span>
          <button class="primary" onclick={() => store.restartProxy(saved.profile.id)}>Restart to Apply</button>
        </div>
      {/if}
      {#if saveNote?.reloadError}
        <p class="reason" role="alert">
          Saved, but the running Proxy kept its previous routing: {saveNote.reloadError}
        </p>
      {/if}
      {#if reason}<p class="reason" role="alert">{reason}</p>{/if}
      {#if errors.name}<p class="field-error">{errors.name}</p>{/if}

      <div class="tab-list" role="tablist" aria-label="Proxy settings">
        {#each TABS as tab, index (tab.label)}
          {@const count = errorCounts[index] ?? 0}
          {@const meta =
            index === ROUTING_TAB && proxy.routing.rules.length > 0
              ? String(proxy.routing.rules.length)
              : index === PROFILES_TAB && proxy.profiles.length > 0
                ? String(proxy.profiles.length)
                : index === FILTER_TAB && chosenLists.length > 0
                  ? `${chosenLists.length}`
                  : index === MITM_TAB && proxy.mitm !== null
                    ? "On"
                    : null}
          <button
            bind:this={tabButtons[index]}
            type="button"
            class="tab"
            class:active={activeTab === index}
            role="tab"
            id={tabId(index)}
            aria-selected={activeTab === index}
            aria-controls={panelId(index)}
            tabindex={activeTab === index ? 0 : -1}
            onclick={() => pickTab(index)}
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

      <div class="tab-panel" role="tabpanel" id={panelId(ROUTING_TAB)} aria-labelledby={tabId(ROUTING_TAB)} hidden={activeTab !== ROUTING_TAB}>
        <ProxyRoutingTab
          {quickAction}
          savedId={saved?.profile.id ?? null}
          visible={activeTab === ROUTING_TAB}
          running={isRunning}
        />
      </div>
      <div class="tab-panel" role="tabpanel" id={panelId(PROFILES_TAB)} aria-labelledby={tabId(PROFILES_TAB)} hidden={activeTab !== PROFILES_TAB}>
        <ProxyProfilesTab />
      </div>
      <div class="tab-panel" role="tabpanel" id={panelId(LISTENERS_TAB)} aria-labelledby={tabId(LISTENERS_TAB)} hidden={activeTab !== LISTENERS_TAB}>
        <ProxyListenersTab />
        <SocksBlockWebCard
          checked={proxy.socks_block_web}
          onToggle={(socks_block_web) => store.updateProxyDraft((p) => ({ ...p, socks_block_web }))}
        />
      </div>
      <div class="tab-panel" role="tabpanel" id={panelId(FILTER_TAB)} aria-labelledby={tabId(FILTER_TAB)} hidden={activeTab !== FILTER_TAB}>
        <FilterEditor
          title="Global filter"
          scope="global"
          allow={rules.allow}
          block={rules.block}
          {errors}
          errorPrefix="filter."
          onChange={setRules}
          lists={{
            mode: filterMode(proxy.filter, chosenLists),
            chosen: chosenLists,
            onMode: setFilterMode,
            onChange: setBlockLists,
            blockedFor,
            visible: activeTab === FILTER_TAB,
            running: isRunning,
            onAllow: allowSite,
            blockPrivate: proxy.block_private_networks,
            onBlockPrivate: (block_private_networks) => store.updateProxyDraft((p) => ({ ...p, block_private_networks })),
          }}
        />
      </div>
      <div class="tab-panel" role="tabpanel" id={panelId(MITM_TAB)} aria-labelledby={tabId(MITM_TAB)} hidden={activeTab !== MITM_TAB}>
        <MitmTab
          target={{
            mitm: proxy.mitm,
            errors,
            set: (mitm) => store.updateProxyDraft((p) => ({ ...p, mitm })),
          }}
        />
      </div>
      <div class="tab-panel" role="tabpanel" id={panelId(IMPORT_TAB)} aria-labelledby={tabId(IMPORT_TAB)} hidden={activeTab !== IMPORT_TAB}>
        <ProxyImportExportTab />
      </div>
      <div class="tab-panel" role="tabpanel" id={panelId(GENERAL_TAB)} aria-labelledby={tabId(GENERAL_TAB)} hidden={activeTab !== GENERAL_TAB}>
        <ProxyLoggingTab />
      </div>
    </div>
  </main>
{/if}

<style>
  /* Seven tabs do not fit a narrow window in one row. */
  .tab-list {
    flex-wrap: wrap;
  }
  .applied:disabled {
    color: var(--ok);
    opacity: 1;
  }
  .listener-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-left: auto;
  }
  .port-chip {
    min-height: 25px;
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--surface);
    border-color: var(--border);
    font-size: 11.5px;
    gap: 5px;
  }
  .port-chip .proto {
    font-size: 10px;
    font-weight: 700;
    color: var(--subtle);
  }
</style>
