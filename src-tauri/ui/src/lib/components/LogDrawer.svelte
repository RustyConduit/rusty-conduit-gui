<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorMessage } from "../api";
  import { targetColor } from "../colors";
  import {
    appendBounded,
    clientTraffic,
    formatDateTime,
    formatTime,
    logLevel,
    passesLevel,
    stripLeadingTimestamp,
    type LogFilter,
    type LogLevel,
  } from "../format";
  import { formatTargetLabel, ruleLabelText } from "../routingRows";
  import { store, type LogTarget } from "../stores.svelte";
  import type { AccessRecordView, LogLine } from "../types";
  import Icon from "./Icon.svelte";

  const ROW_HEIGHT = 24;
  const OVERSCAN = 10;
  const POLL_MS = 1_000;
  /** The runtime keeps this many lines and records per target, so the view keeps as many. */
  const MAX_ROWS = 2_000;
  const LOG_HEIGHT_KEY = "rcg.logDrawerHeight";
  const MIN_LOG_HEIGHT = 140;
  // Hidden until inline log row actions are reworked (see docs/TODO.md).
  const SHOW_INLINE_LOG_ACTIONS = false;

  /** `app`: the text log. `access`: HTTP and SOCKS access records of a Proxy. */
  type KindFilter = "all" | "app" | "access" | "http" | "socks";

  type Row =
    | { type: "text"; key: string; time: number; level: LogLevel; line: LogLine }
    | { type: "access"; key: string; time: number; level: LogLevel; record: AccessRecordView };

  let lines = $state.raw<LogLine[]>([]);
  let records = $state.raw<AccessRecordView[]>([]);
  let filter = $state<LogFilter>("all");
  let kind = $state<KindFilter>("all");
  let profileFilter = $state("");
  let ruleFilter = $state("");
  let query = $state("");
  let paused = $state(false);
  let autoscroll = $state(true);
  let error = $state<string | null>(null);
  let copied = $state(false);
  let scrollTop = $state(0);
  let viewportHeight = $state(0);
  let viewport = $state<HTMLDivElement | null>(null);
  let drawerEl = $state<HTMLElement | null>(null);
  let drawerHeight = $state<number | null>(readStoredHeight());
  let drawerDrag = $state<{ startY: number; startHeight: number } | null>(null);
  /** Bumped on clear and target change, so a response already in flight is ignored. */
  let generation = 0;
  /** `seq` of the newest line and record held, so each poll fetches only newer ones. */
  let lineCursor: number | null = null;
  let recordCursor: number | null = null;

  function readStoredHeight(): number | null {
    try {
      const raw = localStorage.getItem(LOG_HEIGHT_KEY);
      if (!raw) return null;
      const n = Number(raw);
      return Number.isFinite(n) && n >= MIN_LOG_HEIGHT ? n : null;
    } catch {
      return null;
    }
  }

  function saveDrawerHeight(height: number | null) {
    try {
      if (height === null) localStorage.removeItem(LOG_HEIGHT_KEY);
      else localStorage.setItem(LOG_HEIGHT_KEY, String(height));
    } catch {
      // Ignore storage errors in restricted webviews.
    }
  }

  function clampDrawerHeight(height: number): number {
    const parentHeight = drawerEl?.parentElement?.getBoundingClientRect().height ?? window.innerHeight;
    const max = Math.max(MIN_LOG_HEIGHT, Math.floor(parentHeight - 120));
    return Math.round(Math.min(max, Math.max(MIN_LOG_HEIGHT, height)));
  }

  function startDrawerResize(event: PointerEvent) {
    if (event.button !== 0 || !store.logsOpen || !drawerEl) return;
    event.preventDefault();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    drawerDrag = { startY: event.clientY, startHeight: Math.round(drawerEl.getBoundingClientRect().height) };
  }

  function moveDrawerResize(event: PointerEvent) {
    if (!drawerDrag) return;
    drawerHeight = clampDrawerHeight(drawerDrag.startHeight + (drawerDrag.startY - event.clientY));
  }

  function endDrawerResize() {
    if (!drawerDrag) return;
    drawerDrag = null;
    saveDrawerHeight(drawerHeight);
  }

  function onDrawerResizeKeydown(event: KeyboardEvent) {
    if (!store.logsOpen || !drawerEl) return;
    if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      event.preventDefault();
      const delta = event.key === "ArrowUp" ? 20 : -20;
      const current = drawerHeight ?? Math.round(drawerEl.getBoundingClientRect().height);
      drawerHeight = clampDrawerHeight(current + delta);
      saveDrawerHeight(drawerHeight);
    }
  }

  function resetDrawerHeight() {
    drawerHeight = null;
    saveDrawerHeight(null);
  }

  /** The selected item of the open view; the last explicit target otherwise. */
  const target = $derived.by<LogTarget | null>(() => {
    if (store.view === "proxy" && store.selectedProxy) return { kind: "proxy", id: store.selectedProxy.profile.id };
    if (store.view === "tunnel" && store.selectedTunnel) return { kind: "tunnel", id: store.selectedTunnel.profile.id };
    return store.logTarget;
  });
  const targetKey = $derived(target ? `${target.kind}:${target.id}` : null);
  const isProxy = $derived(target?.kind === "proxy");
  const targetProxy = $derived(
    target?.kind === "proxy" ? (store.proxies.find((p) => p.profile.id === target.id)?.profile ?? null) : null,
  );
  const tunnels = $derived(store.tunnels.map((t) => t.profile));
  const targetName = $derived.by(() => {
    if (!target) return null;
    if (target.kind === "proxy") return targetProxy?.name ?? null;
    if (target.kind === "tunnel") return store.tunnels.find((t) => t.profile.id === target.id)?.profile.name ?? null;
  });

  const profiles = $derived([...new Set(records.map((r) => r.profile).filter((p) => p))].sort());
  const rules = $derived([...new Set(records.map((r) => r.rule).filter((r) => r))].sort());

  const accessLevel = (record: AccessRecordView): LogLevel => {
    const code = Number(record.status);
    if (Number.isFinite(code) && code >= 500) return "error";
    if (Number.isFinite(code) && code >= 400) return "warn";
    if (!Number.isFinite(code) && !["succeeded", "ok", "success"].includes(record.status.toLowerCase())) return "warn";
    return "info";
  };

  function statusTone(record: AccessRecordView): "ok" | "accent" | "busy" | "alert" {
    const code = Number(record.status);
    if (Number.isFinite(code)) {
      if (code >= 500) return "alert";
      if (code >= 400) return "busy";
      if (code >= 300) return "accent";
      return "ok";
    }
    const lower = record.status.toLowerCase();
    if (["succeeded", "ok", "success"].includes(lower)) return "ok";
    if (lower.includes("block") || lower.includes("refus") || lower.includes("deny")) return "busy";
    return "alert";
  }

  function statusShort(status: string): string {
    const lower = status.toLowerCase();
    if (lower === "succeeded" || lower === "success") return "OK";
    return status.length > 7 ? status.slice(0, 7) : status;
  }

  /** Logarithmic 0..100 width for the micro latency bar (1ms -> 8%, 1000ms+ -> 100%). */
  function durationPct(ms: number): number {
    if (ms <= 0) return 4;
    return Math.min(100, Math.max(6, Math.round((Math.log10(ms + 1) / 3) * 100)));
  }

  function durationColor(ms: number): string {
    if (ms >= 500) return "var(--alert)";
    if (ms >= 150) return "var(--busy)";
    return "var(--ok)";
  }

  const accessText = (r: AccessRecordView) => {
    const { down, up } = clientTraffic(r);
    return (
      `${r.kind.toUpperCase()} ${r.method} ${r.target} ${r.status} rule=${r.rule || "-"} profile=${r.profile || "-"} ` +
      `via=${r.upstream} ${r.client}${r.mitm ? " mitm" : ""} ↓${down} ↑${up} ${r.duration_ms}ms`
    );
  };

  const allRows = $derived.by<Row[]>(() => {
    const text: Row[] = lines.map((line) => ({
      type: "text",
      key: `t${line.seq}`,
      time: line.timestamp,
      level: logLevel(line.text),
      line: { ...line, text: stripLeadingTimestamp(line.text) },
    }));
    const access: Row[] = records.map((record) => ({
      type: "access",
      key: `a${record.seq}`,
      time: record.ts_ms / 1000,
      level: accessLevel(record),
      record,
    }));
    return access.length === 0 ? text : [...text, ...access].sort((a, b) => a.time - b.time);
  });

  const visibleRows = $derived.by(() => {
    const needle = query.trim().toLowerCase();
    return allRows.filter((row) => {
      if (!passesLevel(row.level, filter)) return false;
      if (row.type === "text") {
        if (kind !== "all" && kind !== "app") return false;
        if (profileFilter || ruleFilter) return false;
        return !needle || row.line.text.toLowerCase().includes(needle);
      }
      const r = row.record;
      if (kind === "app" || ((kind === "http" || kind === "socks") && r.kind !== kind)) return false;
      if (profileFilter && r.profile !== profileFilter) return false;
      if (ruleFilter && r.rule !== ruleFilter) return false;
      return !needle || accessText(r).toLowerCase().includes(needle);
    });
  });

  const firstRow = $derived(Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN));
  const lastRow = $derived(
    Math.min(visibleRows.length, Math.ceil((scrollTop + viewportHeight) / ROW_HEIGHT) + OVERSCAN),
  );
  const rows = $derived(visibleRows.slice(firstRow, lastRow));

  // A different target starts with an empty view and no access filters.
  $effect(() => {
    void targetKey;
    untrack(() => {
      generation += 1;
      lines = [];
      records = [];
      lineCursor = null;
      recordCursor = null;
      error = null;
      autoscroll = true;
      profileFilter = "";
      ruleFilter = "";
      if (kind !== "all" && kind !== "app") kind = "all";
    });
  });

  // Logs are fetched only while the drawer is open and not paused.
  $effect(() => {
    const current = target;
    if (!store.logsOpen || paused || current === null) return;

    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const load = async () => {
      const startedAt = generation;
      try {
        let newLines: LogLine[];
        let newRecords: AccessRecordView[] = [];
        if (current.kind === "proxy") {
          [newLines, newRecords] = await Promise.all([
            api.getProxyLogs(current.id, null, lineCursor),
            api.getProxyAccessRecords(current.id, null, recordCursor),
          ]);
        } else {
          newLines = await api.getTunnelLogs(current.id, null, lineCursor);
        }
        if (cancelled || startedAt !== generation) return;
        const lastLine = newLines[newLines.length - 1];
        if (lastLine) {
          lines = appendBounded(lines, newLines, MAX_ROWS);
          lineCursor = lastLine.seq;
        }
        const lastRecord = newRecords[newRecords.length - 1];
        if (lastRecord) {
          records = appendBounded(records, newRecords, MAX_ROWS);
          recordCursor = lastRecord.seq;
        }
        error = null;
      } catch (e) {
        if (!cancelled) error = errorMessage(e);
      }
      if (!cancelled) timer = setTimeout(load, POLL_MS);
    };
    void load();

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });

  // A reopened drawer has a new viewport that starts at the top.
  $effect(() => {
    if (!store.logsOpen) scrollTop = 0;
  });

  $effect(() => {
    void visibleRows.length;
    if (autoscroll && viewport) viewport.scrollTop = viewport.scrollHeight;
  });

  function onScroll() {
    if (!viewport) return;
    scrollTop = viewport.scrollTop;
    const distance = viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop;
    autoscroll = distance < ROW_HEIGHT;
  }

  async function clearLogs() {
    const current = target;
    if (current === null) return;
    try {
      if (current.kind === "proxy") await api.clearProxyLogs(current.id);
      else await api.clearTunnelLogs(current.id);
      generation += 1;
      lines = [];
      records = [];
      lineCursor = null;
      recordCursor = null;
      scrollTop = 0;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function copyLogs() {
    const text = visibleRows
      .map((row) => `${formatDateTime(row.time)} ${row.type === "text" ? row.line.text : accessText(row.record)}`)
      .join("\n");
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 1_500);
    } catch {
      error = "Could not copy to the clipboard.";
    }
  }

  function quickAction(action: "test_route" | "create_rule", record: AccessRecordView) {
    if (target?.kind !== "proxy") return;
    store.requestProxyQuickAction(action, target.id, record.target, record.kind);
  }
</script>

<section
  class="log-drawer"
  class:open={store.logsOpen}
  aria-label="Logs"
  bind:this={drawerEl}
  style:flex-basis={store.logsOpen && drawerHeight !== null ? `${drawerHeight}px` : undefined}
>
  {#if store.logsOpen}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="resize-handle-y"
      class:active={drawerDrag !== null}
      role="separator"
      aria-orientation="horizontal"
      aria-label="Resize logs"
      tabindex="0"
      title="Drag to resize logs (double-click to reset)"
      onpointerdown={startDrawerResize}
      onpointermove={moveDrawerResize}
      onpointerup={endDrawerResize}
      onpointercancel={endDrawerResize}
      onkeydown={onDrawerResizeKeydown}
      ondblclick={resetDrawerHeight}
    ></div>
  {/if}
  <div class="log-toolbar">
    <button
      class="log-toggle"
      aria-expanded={store.logsOpen}
      onclick={() => (store.logsOpen = !store.logsOpen)}
    >
      <Icon name={store.logsOpen ? "chevron-down" : "chevron-right"} size={14} />
      <Icon name="logs" size={14} />
      <span>Logs{#if targetName}: {targetName}{/if}</span>
    </button>

    {#if store.logsOpen}
      {#if isProxy}
        <select aria-label="Log kind" bind:value={kind}>
          <option value="all">All kinds</option>
          <option value="app">App log</option>
          <option value="access">Access (HTTP + SOCKS)</option>
          <option value="http">HTTP access</option>
          <option value="socks">SOCKS access</option>
        </select>
      {/if}
      <select aria-label="Log level" bind:value={filter}>
        <option value="all">All levels</option>
        <option value="error">Errors</option>
        <option value="warn">Warnings and up</option>
        <option value="info">Info and up</option>
        <option value="debug">Debug and up</option>
      </select>
      {#if isProxy}
        <select aria-label="Profile" bind:value={profileFilter}>
          <option value="">All profiles</option>
          {#each profiles as name (name)}<option value={name}>{name}</option>{/each}
        </select>
        <select aria-label="Rule" bind:value={ruleFilter}>
          <option value="">All rules</option>
          {#each rules as name (name)}<option value={name}>{name}</option>{/each}
        </select>
      {/if}
      <input type="search" placeholder="Search logs" aria-label="Search logs" bind:value={query} />
      <span class="log-count">{visibleRows.length} / {allRows.length}</span>
      <span class="spacer"></span>
      {#if error}<span class="log-error" role="alert">{error}</span>{/if}
      <button aria-pressed={paused} onclick={() => (paused = !paused)}>
        {paused ? "Resume" : "Pause"}
      </button>
      <label class="check">
        <input type="checkbox" bind:checked={autoscroll} /> Autoscroll
      </label>
      <button disabled={visibleRows.length === 0} onclick={copyLogs}>
        <Icon name={copied ? "check" : "copy"} size={13} />
        {copied ? "Copied" : "Copy"}
      </button>
      <button disabled={target === null} onclick={clearLogs}>Clear</button>
    {/if}
  </div>

  {#if store.logsOpen}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class="log-viewport"
      role="log"
      tabindex="0"
      aria-label="Log lines"
      bind:this={viewport}
      bind:clientHeight={viewportHeight}
      onscroll={onScroll}
    >
      {#if visibleRows.length === 0}
        <p class="log-empty">
          {target === null ? "Select a saved Proxy or Tunnel to see its logs." : "No log lines."}
        </p>
      {:else}
        <div class="log-spacer" style:height="{visibleRows.length * ROW_HEIGHT}px">
          <div class="log-rows" style:transform="translateY({firstRow * ROW_HEIGHT}px)">
            {#each rows as row (row.key)}
              {#if row.type === "text"}
                <div class="log-row {row.level}" style:height="{ROW_HEIGHT}px">
                  <span class="log-time">{formatDateTime(row.time)}</span>
                  <span class="lvl-tag {row.level}">{row.level.toUpperCase()}</span>
                  <span class="log-text">{row.line.text}</span>
                </div>
              {:else}
                {@const r = row.record}
                {@const traffic = clientTraffic(r)}
                {@const profColor = targetColor(r.profile || "direct", targetProxy?.profiles ?? [])}
                {@const profLabel = r.profile ? formatTargetLabel(r.profile, tunnels, targetProxy?.profiles ?? []) : "-"}
                <div class="log-row access-row {row.level}" style:height="{ROW_HEIGHT}px" title={accessText(r)}>
                  <span class="log-time">{formatTime(row.time)}</span>
                  <span class="proto-tag" class:socks={r.kind === "socks"}>{r.kind.toUpperCase()}</span>
                  <span class="status-tag {statusTone(r)}">{statusShort(r.status)}</span>
                  <span class="access-method">{r.method}</span>
                  <span class="access-target">{r.target}</span>
                  <span class="access-rule">{r.rule ? ruleLabelText(r.rule) : "Default"}</span>
                  <span class="access-profile">
                    <span class="swatch" style:background={profColor} aria-hidden="true"></span>
                    <span class="truncate">{profLabel}</span>
                  </span>
                  <span class="access-mitm">
                    {#if r.mitm}<span class="mitm-tag">MITM</span>{/if}
                  </span>
                  <span class="access-bytes num">↓{traffic.down} ↑{traffic.up}</span>
                  <span class="access-dur num">
                    <span class="dur-bar" aria-hidden="true">
                      <span
                        class="dur-fill"
                        style:width={`${durationPct(r.duration_ms)}%`}
                        style:background={durationColor(r.duration_ms)}
                      ></span>
                    </span>
                    <span class="dur-ms">{r.duration_ms}ms</span>
                  </span>
                  {#if SHOW_INLINE_LOG_ACTIONS}
                    <span class="log-actions">
                      <button
                        type="button"
                        title={`Open the Route Tester with ${r.target}`}
                        onclick={() => quickAction("test_route", r)}
                      >Test route</button>
                      <button
                        type="button"
                        title={`Add a routing rule for ${r.target}`}
                        onclick={() => quickAction("create_rule", r)}
                      >Create rule for this host…</button>
                    </span>
                  {/if}
                </div>
              {/if}
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}
</section>

<style>
  .lvl-tag {
    font-size: 9.5px;
    font-weight: 700;
    padding: 0 5px;
    line-height: 16px;
    border-radius: 4px;
    background: var(--surface-2);
    color: var(--muted);
  }
  .lvl-tag.error {
    background: var(--alert-soft);
    color: var(--alert);
  }
  .lvl-tag.warn {
    background: var(--busy-soft);
    color: var(--busy);
  }
  .lvl-tag.info {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .access-row {
    gap: 8px;
  }
  .proto-tag {
    flex: none;
    width: 44px;
    text-align: center;
    font-size: 9.5px;
    font-weight: 700;
    line-height: 16px;
    border-radius: 4px;
    background: var(--accent-soft);
    color: var(--accent);
  }
  .proto-tag.socks {
    background: var(--ssh-soft);
    color: var(--ssh);
  }
  .status-tag {
    flex: none;
    min-width: 36px;
    padding: 0 5px;
    text-align: center;
    font-size: 10px;
    font-weight: 700;
    line-height: 16px;
    border-radius: 4px;
    font-variant-numeric: tabular-nums;
  }
  .status-tag.ok {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .status-tag.accent {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .status-tag.busy {
    background: var(--busy-soft);
    color: var(--busy);
  }
  .status-tag.alert {
    background: var(--alert-soft);
    color: var(--alert);
  }
  .access-method {
    flex: none;
    width: 56px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .access-target {
    flex: 1 1 200px;
    min-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text);
  }
  .access-rule {
    flex: none;
    width: 96px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .access-profile {
    flex: none;
    width: 120px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    overflow: hidden;
  }
  .access-mitm {
    flex: none;
    width: 38px;
    display: inline-flex;
    justify-content: center;
  }
  .mitm-tag {
    font-size: 9.5px;
    font-weight: 700;
    line-height: 16px;
    padding: 0 4px;
    border-radius: 4px;
    background: var(--accent-soft);
    color: var(--accent);
  }
  .access-bytes {
    flex: none;
    width: 132px;
    text-align: right;
    color: var(--muted);
  }
  .access-dur {
    flex: none;
    width: 88px;
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }
  .dur-bar {
    width: 34px;
    height: 5px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
    flex: none;
  }
  .dur-fill {
    display: block;
    height: 100%;
    border-radius: 999px;
  }
  .dur-ms {
    min-width: 44px;
    text-align: right;
    color: var(--muted);
  }
  .log-actions {
    display: inline-flex;
    gap: 4px;
  }
  .log-actions button {
    font-size: 0.75em;
    line-height: 1;
    padding: 1px 6px;
  }
</style>
