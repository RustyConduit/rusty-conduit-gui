<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorMessage } from "../api";
  import { hasSubdomains, listName } from "../blockLists";
  import { formatDateTime, formatTime } from "../format";
  import { store } from "../stores.svelte";
  import type { BlockedHost, ProxyId } from "../types";

  interface Props {
    proxyId: ProxyId;
    /** The Filter tab is the open one. */
    visible: boolean;
    running: boolean;
    /** Adds the exception to the draft. Returns false when it was there already. */
    onAllow: (host: string, includeSubdomains: boolean) => boolean;
  }

  let { proxyId, visible, running, onAllow }: Props = $props();

  const POLL_MS = 2_000;
  const uid = $props.id();

  let hosts = $state.raw<BlockedHost[] | null>(null);
  let error = $state<string | null>(null);
  let windowHidden = $state(document.hidden);
  /** The host whose choice is open. */
  let choosing = $state<string | null>(null);
  let outcome = $state<"added" | "present" | null>(null);
  /** Bumped on Clear, so a response already in flight is ignored. */
  let generation = 0;
  let allowButtons = $state<Record<string, HTMLButtonElement | null>>({});

  // Derived, so that a new snapshot of the same Proxy does not restart the polling.
  const id = $derived(proxyId);
  const watching = $derived(visible && !windowHidden);
  const note = $derived(
    outcome === "added" && store.proxyDirty
      ? "Added. Save to apply."
      : outcome === "present"
        ? "Already in your exceptions."
        : "",
  );

  // Once saved or discarded, the note no longer describes the draft.
  $effect(() => {
    if (!store.proxyDirty) untrack(() => outcome === "added" && (outcome = null));
  });

  // A stopped Proxy blocks nothing new, so its hosts are loaded once.
  $effect(() => {
    const current = id;
    const repeat = running;
    if (!watching) return;

    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const load = async () => {
      const startedAt = generation;
      try {
        const next = await api.getBlockedHosts(current);
        if (cancelled) return;
        if (startedAt === generation) hosts = next;
        error = null;
      } catch (e) {
        if (!cancelled) error = errorMessage(e);
      }
      if (!cancelled && repeat) timer = setTimeout(load, POLL_MS);
    };
    void load();

    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  });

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
    allowButtons[host]?.focus();
  }

  function allow(host: string, includeSubdomains: boolean) {
    outcome = onAllow(host, includeSubdomains) ? "added" : "present";
    closeChoice(host);
  }

  async function clear() {
    try {
      await api.clearBlockedHosts(id);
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
    <h2 id={`${uid}-heading`}>Recently blocked</h2>
    <span class="outcome" role="status">{note}</span>
    <button type="button" disabled={!hosts?.length} onclick={clear}>Clear</button>
  </div>

  {#if error}<span class="field-error" role="alert">{error}</span>{/if}

  {#if hosts?.length}
    <ul aria-labelledby={`${uid}-heading`}>
      {#each hosts as entry (entry.host)}
        <li>
          <div class="site">
            <span class="site-text">
              <span>
                <code>{entry.host}</code>
                {#if entry.count > 1}<span class="muted">×{entry.count.toLocaleString()}</span>{/if}
              </span>
              <small class="muted">{entry.lists.map((list) => listName(list, store.blockLists)).join(", ")}</small>
            </span>
            <small class="muted time" title="Last blocked">{lastSeen(entry.last_seen)}</small>
            <button
              type="button"
              bind:this={allowButtons[entry.host]}
              aria-label={`Allow ${entry.host}`}
              aria-expanded={choosing === entry.host}
              onclick={() => toggleChoice(entry.host)}
            >
              Allow
            </button>
          </div>
          {#if choosing === entry.host}
            <!-- svelte-ignore a11y_no_static_element_interactions (Escape only closes what its buttons offer) -->
            <div class="choice" onkeydown={(e) => e.key === "Escape" && closeChoice(entry.host)}>
              <button type="button" title={entry.host} onclick={() => allow(entry.host, false)}>This site</button>
              {#if hasSubdomains(entry.host)}
                <button type="button" title={`${entry.host} and *.${entry.host}`} onclick={() => allow(entry.host, true)}>
                  This site and its subdomains
                </button>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if hosts}
    <p class="muted">Nothing blocked since the app started.</p>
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
  }
  li {
    padding: 6px;
    border-top: 1px solid var(--border);
  }
  li:first-child {
    border-top: 0;
  }
  .site {
    display: flex;
    align-items: center;
    gap: 10px;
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
