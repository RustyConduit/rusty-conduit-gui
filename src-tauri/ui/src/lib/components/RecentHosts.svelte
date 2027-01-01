<script lang="ts" generics="T extends RecentHost">
  // The hosts a Proxy handled recently, each with one action. Used for blocked and routed sites.
  import { untrack, type Snippet } from "svelte";
  import { errorMessage } from "../api";
  import { hasSubdomains } from "../blockLists";
  import { formatDateTime, formatTime } from "../format";
  import { store } from "../stores.svelte";
  import type { ProxyId, RecentHost } from "../types";

  interface Props {
    title: string;
    empty: string;
    lastSeenTitle: string;
    proxyId: ProxyId;
    /** The tab that holds this card is the open one. */
    visible: boolean;
    running: boolean;
    load: (id: ProxyId) => Promise<T[]>;
    clear: (id: ProxyId) => Promise<void>;
    /** The second line of an entry. */
    detail: Snippet<[T]>;
    /** The button of every entry, such as "Allow". */
    action: string;
    /** Changes the draft. Returns false when it held the same already. */
    onPick: (host: string, includeSubdomains: boolean) => boolean;
    addedNote: string;
    presentNote: string;
    /** Return to the entry's button after a choice, unless `onPick` moves the focus itself. */
    refocus?: boolean;
  }

  let {
    title,
    empty,
    lastSeenTitle,
    proxyId,
    visible,
    running,
    load,
    clear,
    detail,
    action,
    onPick,
    addedNote,
    presentNote,
    refocus = true,
  }: Props = $props();

  const POLL_MS = 2_000;
  const uid = $props.id();

  let hosts = $state.raw<T[] | null>(null);
  let error = $state<string | null>(null);
  let windowHidden = $state(document.hidden);
  /** The host whose choice is open. */
  let choosing = $state<string | null>(null);
  let outcome = $state<"added" | "present" | null>(null);
  /** Bumped on Clear, so a response already in flight is ignored. */
  let generation = 0;
  /** The pointer or the focus is in the list: entries must not move under it. */
  let hovered = $state(false);
  let focused = $state(false);
  let actionButtons = $state<Record<string, HTMLButtonElement | null>>({});

  // Derived, so that a new snapshot of the same Proxy does not restart the polling.
  const id = $derived(proxyId);
  const watching = $derived(visible && !windowHidden);
  const held = $derived(hovered || focused || choosing !== null);
  const maxCount = $derived(Math.max(1, ...(hosts ?? []).map((entry) => entry.count)));
  const isBlockedTone = $derived(action.toLowerCase() === "allow");
  const note = $derived(
    outcome === "added" && store.proxyDirty
      ? addedNote
      : outcome === "present"
        ? presentNote
        : "",
  );

  // Once saved or discarded, the note no longer describes the draft.
  $effect(() => {
    if (!store.proxyDirty) untrack(() => outcome === "added" && (outcome = null));
  });

  // A stopped Proxy handles nothing new, so its hosts are loaded once.
  $effect(() => {
    const current = id;
    const repeat = running;
    if (!watching) return;

    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const poll = async () => {
      const startedAt = generation;
      try {
        const next = await load(current);
        if (cancelled) return;
        if (startedAt === generation) hosts = untrack(() => held) && hosts ? updated(hosts, next) : next;
        error = null;
      } catch (e) {
        if (!cancelled) error = errorMessage(e);
      }
      if (!cancelled && repeat) timer = setTimeout(poll, POLL_MS);
    };
    void poll();

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });

  /** The entries in view with their new counts, in the order they are shown. */
  function updated(shown: T[], next: T[]): T[] {
    const byHost = new Map(next.map((entry) => [entry.host, entry]));
    return shown.map((entry) => byHost.get(entry.host) ?? entry);
  }

  /** The time of day, with the date when it was not today. */
  function lastSeen(ms: number): string {
    const today = new Date(ms).toDateString() === new Date().toDateString();
    return today ? formatTime(ms / 1000) : formatDateTime(ms / 1000);
  }

  function toggleChoice(host: string) {
    choosing = choosing === host ? null : host;
    outcome = null;
  }

  function closeChoice(host: string) {
    choosing = null;
    actionButtons[host]?.focus();
  }

  function pick(host: string, includeSubdomains: boolean) {
    outcome = onPick(host, includeSubdomains) ? "added" : "present";
    if (refocus) closeChoice(host);
    else choosing = null;
  }

  async function clearAll() {
    try {
      await clear(id);
      generation += 1;
      hosts = [];
      choosing = null;
      outcome = null;
      error = null;
    } catch (e) {
      error = `Could not clear: ${errorMessage(e)}`;
    }
  }
</script>

<svelte:document onvisibilitychange={() => (windowHidden = document.hidden)} />

<section class="card" aria-labelledby={`${uid}-heading`}>
  <div class="card-head">
    <h2 id={`${uid}-heading`}>{title}</h2>
    <span class="outcome" role="status">{note}</span>
    <button type="button" disabled={!hosts?.length} onclick={clearAll}>Clear</button>
  </div>

  {#if error}<span class="field-error" role="alert">{error}</span>{/if}

  {#if hosts?.length}
    <ul
      aria-labelledby={`${uid}-heading`}
      onpointerenter={() => (hovered = true)}
      onpointerleave={() => (hovered = false)}
      onfocusin={() => (focused = true)}
      onfocusout={() => (focused = false)}
    >
      {#each hosts as entry (entry.host)}
        {@const pct = Math.max(4, Math.round((entry.count / maxCount) * 100))}
        <li>
          <div class="freq-bar" class:blocked={isBlockedTone} style:width={`${pct}%`} aria-hidden="true"></div>
          <div class="site">
            <span class="site-text">
              <span>
                <code>{entry.host}</code>
                {#if entry.count > 1}<span class="muted num"> ×{entry.count.toLocaleString()}</span>{/if}
              </span>
              <small class="muted">{@render detail(entry)}</small>
            </span>
            <small class="muted time" title={lastSeenTitle}>{lastSeen(entry.last_seen)}</small>
            <button
              type="button"
              bind:this={actionButtons[entry.host]}
              aria-label={`${action}: ${entry.host}`}
              aria-expanded={choosing === entry.host}
              onclick={() => toggleChoice(entry.host)}
            >
              {action}
            </button>
          </div>
          {#if choosing === entry.host}
            <!-- svelte-ignore a11y_no_static_element_interactions (Escape only closes what its buttons offer) -->
            <div class="choice" onkeydown={(e) => e.key === "Escape" && closeChoice(entry.host)}>
              <button type="button" title={entry.host} onclick={() => pick(entry.host, false)}>This site</button>
              {#if hasSubdomains(entry.host)}
                <button type="button" title={`${entry.host} and *.${entry.host}`} onclick={() => pick(entry.host, true)}>
                  This site and its subdomains
                </button>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if hosts}
    <p class="muted">{empty}</p>
  {/if}
</section>

<style>
  .outcome {
    flex: 1;
    color: var(--ok);
    font-size: 12px;
  }
  ul {
    max-height: 320px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  li {
    position: relative;
    padding: 7px 10px;
    border: 1px solid var(--border);
    border-radius: 7px;
    background: var(--inset);
    overflow: hidden;
  }
  .freq-bar {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    background: var(--accent);
    opacity: 0.08;
    pointer-events: none;
    transition: width 0.25s ease;
  }
  .freq-bar.blocked {
    background: var(--alert);
    opacity: 0.1;
  }
  .site {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .site button {
    flex: none;
  }
  .site-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .time {
    flex: none;
    font-variant-numeric: tabular-nums;
  }
  .choice {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
    margin-top: 6px;
  }
  p {
    margin: 0;
  }
</style>
