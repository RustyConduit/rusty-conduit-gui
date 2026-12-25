<script lang="ts">
  import { api, errorMessage } from "../api";
  import { forwardFlag, forwardLabel, hostPort } from "../portForwards";
  import { store } from "../stores.svelte";
  import type {
    ForwardDirection,
    ForwardProxyProtocol,
    ForwardStatus,
    PortConflict,
    PortForward,
  } from "../types";
  import { isIpAddress, isLoopback, isPort, isProxyForward, isUpstreamOnly } from "../validate";
  import type { CardSort } from "../cardSort.svelte";
  import DragHandle from "./DragHandle.svelte";
  import { chainEditor } from "./JumpChainBuilder.svelte";
  import PortField from "./PortField.svelte";
  import ProxySwitch from "./ProxySwitch.svelte";

  const CHECK_DELAY_MS = 300;

  interface Props {
    forward: PortForward;
    index: number;
    sort: CardSort;
    /** The SSH target's name, for labels. */
    target: string;
    /** Live state while the session runs, or `undefined`. */
    status: ForwardStatus | undefined;
    running: boolean;
    /** Whether the running session uses this forward as it is now. */
    applied: boolean;
    /** Set when this forward is the only listener, so it cannot be switched off. */
    lockedReason?: string;
    onChange: (patch: Partial<PortForward>) => void;
    onDuplicate: () => void;
    onRemove: () => void;
    onSavePreset: () => void;
  }

  let {
    forward,
    index,
    sort,
    target,
    status,
    running,
    applied,
    lockedReason,
    onChange,
    onDuplicate,
    onRemove,
    onSavePreset,
  }: Props = $props();

  const uid = $props.id();
  const ed = chainEditor();
  const errors = $derived(ed.draftErrors);
  const key = (field: string) => `forwards:${forward.id}:${field}`;
  const local = $derived(forward.direction === "local");
  const here = "this computer";
  const listenSide = $derived(local ? here : target);
  const connectSide = $derived(local ? target : here);
  /** No listener on this computer: only Proxies use this forward, over the tunnel. */
  const upstreamOnly = $derived(isUpstreamOnly(forward));
  const complete = $derived(
    (upstreamOnly || (isIpAddress(forward.bind) && isPort(forward.port))) &&
      isPort(forward.dest_port) &&
      !!forward.dest_host.trim(),
  );
  const flag = $derived(complete && !upstreamOnly ? forwardFlag(forward) : null);
  const exposed = $derived(!upstreamOnly && isIpAddress(forward.bind) && !isLoopback(forward.bind));
  const privileged = $derived(local && isPort(forward.port) && forward.port < 1024);

  /** The port to go back to when listening is turned on again. */
  let lastPort = Number.NaN;
  let copied = $state(false);
  let conflicts = $state.raw<PortConflict[]>([]);
  let checkError = $state<string | null>(null);

  async function copyFlag() {
    if (!flag) return;
    try {
      await navigator.clipboard.writeText(flag);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      store.clipboardUrl = flag;
    }
  }

  function setDirection(direction: ForwardDirection) {
    if (direction === forward.direction) return;
    // Each side has its usual destination: a remote forward most often shares a local service.
    const patch: Partial<PortForward> = { direction };
    if (direction === "remote") {
      if (!forward.dest_host.trim()) patch.dest_host = "localhost";
      if (forward.proxy_protocol !== "none") patch.proxy_protocol = "none";
      if (upstreamOnly) patch.port = lastPort;
    }
    onChange(patch);
  }

  function setProtocol(proxy_protocol: ForwardProxyProtocol) {
    // Raw TCP is only reachable through a listener.
    onChange(proxy_protocol === "none" && upstreamOnly ? { proxy_protocol, port: lastPort } : { proxy_protocol });
  }

  function setListening(on: boolean) {
    if (on) {
      onChange({ port: lastPort });
      return;
    }
    lastPort = isPort(forward.port) ? forward.port : Number.NaN;
    // The hidden address must stay valid, and the On switch has nothing left to switch off.
    onChange({ port: 0, enabled: true, ...(isIpAddress(forward.bind) ? {} : { bind: "127.0.0.1" }) });
  }

  // Only a local forward listens on this computer, so only it can clash with other sessions.
  $effect(() => {
    const tunnelId = ed.selected?.profile.id ?? null;
    const { enabled, bind, port } = forward;
    conflicts = [];
    checkError = null;
    if (!local || !enabled || !isIpAddress(bind) || !isPort(port)) return;

    let cancelled = false;
    const timer = setTimeout(async () => {
      try {
        const report = await api.checkPortConflicts(tunnelId, bind, port, 0);
        if (!cancelled) conflicts = report.conflicts;
      } catch (error) {
        if (!cancelled) checkError = errorMessage(error);
      }
    }, CHECK_DELAY_MS);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });
</script>

<section
  class="card forward-card"
  class:inactive={!forward.enabled}
  class:dragging={sort.from === index}
  class:drop-before={sort.dropBefore(index)}
  class:drop-after={sort.dropAfter(index)}
  data-card-index={index}
  aria-labelledby={`${uid}-heading`}
>
  <div class="card-head">
    <div class="card-title">
      <DragHandle {sort} {index} label={`port forward ${index + 1}`} />
      <h2 id={`${uid}-heading`}>
        {local ? "Local" : "Remote"} <small class="muted">{local ? "-L" : "-R"}{forward.name.trim() ? ` · ${forward.name.trim()}` : ""}</small>
      </h2>
    </div>
    <div class="forward-actions">
      {#if upstreamOnly && !status}
        <span class="pill idle" title="Proxies use this forward through the tunnel. No port is open on this computer.">Upstream only</span>
      {:else if running && (!applied || upstreamOnly)}
        <span class="pill muted" title="Save, then stop and start the session to use this change">Restart to apply</span>
      {:else if running && forward.enabled}
        {#if status?.error}
          <span class="pill alert" title={status.error}>Failed</span>
        {:else if status}
          <span class="pill ok">Listening</span>
        {:else}
          <span class="pill muted" title="A remote forward listens while the session is connected">Waiting</span>
        {/if}
      {/if}
      {#if !upstreamOnly}
        <ProxySwitch name={`Port forward ${forwardLabel(forward)}`} on={forward.enabled} {lockedReason} onToggle={(enabled) => onChange({ enabled })} />
      {/if}
      <button type="button" title="Add a copy of this forward" onclick={onDuplicate}>Duplicate</button>
      <button type="button" class="icon danger" title="Remove this forward" aria-label="Remove this forward" onclick={onRemove}>✕</button>
    </div>
  </div>

  <fieldset class="card-body">
    <legend class="sr-only">Port forward settings</legend>
    <div class="field-row">
      <div class="field">
        <span id={`${uid}-direction`}>Direction</span>
        <div class="segmented" role="group" aria-labelledby={`${uid}-direction`}>
          <button type="button" aria-pressed={local} onclick={() => setDirection("local")} title="ssh -L: listen here, connect from the target">
            Local -L
          </button>
          <button type="button" aria-pressed={!local} onclick={() => setDirection("remote")} title="ssh -R: listen on the target, connect from here">
            Remote -R
          </button>
        </div>
      </div>
      <label class="field grow">
        <span>Name <small class="muted">optional</small></span>
        <input data-card-name value={forward.name} placeholder={local ? "(ie: Database, Web UI, Proxy, etc.)" : "(ie: Dev server, Webhook, etc.)"} oninput={(e) => onChange({ name: e.currentTarget.value })} />
      </label>
    </div>

    <div class="field-row">
      {#if !upstreamOnly}
        <div class="field grow">
          <label class="field">
            Listen on {listenSide}
            <input
              value={forward.bind}
              spellcheck="false"
              aria-invalid={!!errors[key("bind")]}
              oninput={(e) => onChange({ bind: e.currentTarget.value.trim() })}
            />
          </label>
          {#if errors[key("bind")]}<span class="field-error">{errors[key("bind")]}</span>{/if}
        </div>
        <PortField label="Port" value={forward.port} error={errors[key("port")]} onValue={(port) => onChange({ port })} />
        <span class="forward-arrow" aria-hidden="true">→</span>
      {/if}
      <div class="field grow">
        <label class="field">
          Connect to, from {connectSide}
          <input
            value={forward.dest_host}
            spellcheck="false"
            placeholder={local ? "db.internal" : "localhost"}
            aria-invalid={!!errors[key("dest_host")]}
            oninput={(e) => onChange({ dest_host: e.currentTarget.value })}
          />
        </label>
        {#if errors[key("dest_host")]}<span class="field-error">{errors[key("dest_host")]}</span>{/if}
      </div>
      <PortField label="Port" value={forward.dest_port} error={errors[key("dest_port")]} onValue={(dest_port) => onChange({ dest_port })} />
    </div>

    {#if local}
      <div class="field-row">
        <div class="field grow">
          <label class="field">
            Proxy protocol
            <select
              value={forward.proxy_protocol}
              aria-invalid={!!errors[key("proxy_protocol")]}
              onchange={(e) => setProtocol(e.currentTarget.value as ForwardProxyProtocol)}
            >
              <option value="none">None (raw TCP)</option>
              <option value="http">HTTP proxy</option>
              <option value="socks5">SOCKS5 proxy</option>
            </select>
          </label>
          {#if errors[key("proxy_protocol")]}
            <span class="field-error">{errors[key("proxy_protocol")]}</span>
          {:else}
            <small class="muted">HTTP and SOCKS5 forwards appear as selectable profiles in Proxy Routing.</small>
          {/if}
        </div>
      </div>
      {#if isProxyForward(forward)}
        <label class="check">
          <input type="checkbox" checked={!upstreamOnly} onchange={(e) => setListening(e.currentTarget.checked)} />
          Open a local port
          <small class="muted">not needed when only Proxies in this app use this forward</small>
        </label>
      {/if}
    {/if}

    {#if complete && upstreamOnly}
      <p class="forward-summary">
        <span>
          Proxies that route to this forward reach the proxy at
          <code>{hostPort(forward.dest_host, forward.dest_port)}</code> as seen from {connectSide}. No port is open on this computer.
        </span>
      </p>
    {:else if complete}
      <p class="forward-summary">
        <span>
          Connections to <code>{forward.bind}:{forward.port}</code> on {listenSide} reach
          <code>{forward.dest_host.trim()}:{forward.dest_port}</code> as seen from {connectSide}.
        </span>
        <span class="forward-flag">
          <button type="button" class="link-button" onclick={onSavePreset}>Save as preset</button>
          <code>{flag}</code>
          <button type="button" class="icon" title="Copy the ssh flag" aria-label="Copy the ssh flag" onclick={copyFlag}>
            {copied ? "✓" : "⧉"}
          </button>
        </span>
      </p>
    {/if}

    {#if status?.error && running && applied}<p class="field-error">{status.error}</p>{/if}
    {#if exposed && local}
      <p class="warning">
        This address is not loopback, so other devices on your network can use this forward to
        reach {forward.dest_host.trim() || "the destination"}. Use 127.0.0.1 unless you need otherwise.
      </p>
    {:else if exposed}
      <p class="warning">
        Listening on {forward.bind} on {target} lets other machines there reach this computer, and
        the target's sshd must allow it (<code>GatewayPorts clientspecified</code> or <code>yes</code>).
        Otherwise it listens on loopback only.
      </p>
    {/if}
    {#if privileged}
      <p class="note">Ports below 1024 may need administrator rights on this computer.</p>
    {/if}
    {#if conflicts.length > 0}
      <div class="warning" role="status">
        <strong>Port conflict:</strong>
        <ul>
          {#each conflicts as conflict, index (index)}
            <li>Port {conflict.port}: {conflict.detail}</li>
          {/each}
        </ul>
      </div>
    {/if}
    {#if checkError}<p class="muted">Could not check for port conflicts: {checkError}</p>{/if}
  </fieldset>
</section>
