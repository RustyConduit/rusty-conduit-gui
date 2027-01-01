<script lang="ts">
  import { errorMessage, openExternal } from "../api";
  import { BLOCK_LIST_IDS, isMultiList, stateText, toggleList, withoutMulti } from "../blockLists";
  import { store } from "../stores.svelte";
  import type { BlockListGroup, BlockListView } from "../types";
  import Icon from "./Icon.svelte";

  interface Props {
    chosen: readonly string[];
    /** Why these lists cannot be saved. */
    error?: string;
    onChange: (chosen: string[]) => void;
  }

  let { chosen, error, onChange }: Props = $props();

  const CHECKBOX_GROUPS: { group: Exclude<BlockListGroup, "hagezi_multi">; title: string }[] = [
    { group: "hagezi_targeted", title: "HaGeZi Targeted" },
    { group: "other", title: "Other lists" },
  ];

  const PIPS = [1, 2, 3, 4, 5] as const;
  const SEG_COLORS = ["var(--accent)", "var(--alert)", "var(--ssh)", "var(--composite)", "var(--busy)", "var(--ok)"];

  const uid = $props.id();

  let now = $state(Date.now() / 1000);
  let problem = $state<string | null>(null);

  const inUse = $derived(store.blockLists.some((list) => list.in_use));
  /** Ids from a newer version or an edited config: shown so that they can be removed. */
  const unknown = $derived([...new Set(chosen.filter((id) => !BLOCK_LIST_IDS.includes(id)))]);
  const multiLists = $derived(store.blockLists.filter((list) => list.group === "hagezi_multi"));
  const activeMultiIndex = $derived(multiLists.findIndex((list) => chosen.includes(list.id)));
  /** 0 = Off, 1..N = Light..Ultimate. */
  const selectedLevel = $derived(activeMultiIndex >= 0 ? activeMultiIndex + 1 : 0);
  const activeMulti = $derived(activeMultiIndex >= 0 ? (multiLists[activeMultiIndex] ?? null) : null);

  const includedTitles = $derived(
    activeMultiIndex > 0 ? multiLists.slice(0, activeMultiIndex).map((l) => l.title).join(" + ") : "",
  );

  const selectedViews = $derived(
    store.blockLists.filter((list) => chosen.includes(list.id)),
  );
  const totalNames = $derived(
    selectedViews.reduce((sum, list) => sum + list.names, 0),
  );
  const anyDownloading = $derived(selectedViews.some((list) => list.downloading));

  // Keeps "updated 2 h ago" true while the tab stays open.
  $effect(() => {
    const timer = setInterval(() => (now = Date.now() / 1000), 30_000);
    return () => clearInterval(timer);
  });

  /** The project pages of a group's lists, such as `StevenBlack/hosts`. */
  function projects(lists: BlockListView[]): { url: string; name: string }[] {
    return [...new Set(lists.map((list) => list.homepage))].map((url) => ({
      url,
      name: url.replace("https://github.com/", ""),
    }));
  }

  async function open(event: MouseEvent, url: string) {
    event.preventDefault();
    problem = null;
    try {
      await openExternal(url);
    } catch (e) {
      problem = `Could not open ${url}: ${errorMessage(e)}`;
    }
  }

  async function update() {
    problem = null;
    try {
      await store.updateBlockLists();
    } catch (e) {
      problem = `Could not update: ${errorMessage(e)}`;
    }
  }

  /** Compact count badge for tiles (`241k`, `871k`, `1.2M`). */
  function compactCount(n: number): string {
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
    if (n >= 1_000) return `${Math.round(n / 1_000)}k`;
    return String(n);
  }
</script>

<section class="card" aria-labelledby={`${uid}-heading`}>
  <div class="card-head">
    <h2 id={`${uid}-heading`}>
      <Icon name="shield-check" size={14} />
      Blocklists
      {#if chosen.length > 0}
        <span class="pill accent num">{chosen.length} selected</span>
      {/if}
    </h2>
    <button
      type="button"
      disabled={!inUse || store.updatingBlockLists}
      title={inUse ? undefined : "No saved Proxy uses a list yet. Pick one and save."}
      onclick={update}
    >
      <Icon name="refresh" size={13} />
      {store.updatingBlockLists ? "Updating…" : "Update now"}
    </button>
  </div>

  <!-- Shield Summary Strip -->
  {#if chosen.length > 0}
    <div class="shield-summary" aria-label="Active blocklist summary">
      <div class="shield-stat">
        <strong class="shield-big num">
          {totalNames > 0 ? totalNames.toLocaleString() : anyDownloading ? "Downloading…" : "Pending save"}
        </strong>
        <span class="muted shield-sub">
          {totalNames > 0 ? "blocked domains loaded across selected lists" : "Save this Proxy to download selected lists"}
        </span>
      </div>
      {#if totalNames > 0}
        <div class="shield-bars">
          <div class="shield-stack" role="img" aria-label="Breakdown of loaded blocklist sizes">
            {#each selectedViews.filter((l) => l.names > 0) as list, idx (list.id)}
              <div
                class="shield-seg"
                style:width={`${Math.max(4, (list.names / totalNames) * 100)}%`}
                style:background={SEG_COLORS[idx % SEG_COLORS.length]}
                title={`${list.title}: ${list.names.toLocaleString()} domains`}
              ></div>
            {/each}
          </div>
          <div class="shield-legend num">
            {#each selectedViews.filter((l) => l.names > 0) as list, idx (list.id)}
              <span>
                <span class="swatch" style:background={SEG_COLORS[idx % SEG_COLORS.length]} aria-hidden="true"></span>
                <strong>{list.title}</strong>
                <span class="muted">{list.names.toLocaleString()}</span>
              </span>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}

  <!-- HaGeZi Multi: Cumulative Stepped Cards (Option 1) -->
  <fieldset class="multi-group">
    <div class="group-head">
      <div class="group-head-text">
        <legend>HaGeZi Multi</legend>
        <p class="group-explain muted">
          Each level includes all lighter levels — pick one. Start with <strong>Pro</strong> for everyday use.
        </p>
      </div>
      {#if activeMulti}
        {@const st = stateText(activeMulti, true, Math.max(now, activeMulti.updated_at ?? 0))}
        <small class="list-state {st.tone} num">{st.text}</small>
      {:else}
        <small class="list-state">Off</small>
      {/if}
    </div>

    <div class="tier-cards" role="radiogroup" aria-label="HaGeZi Multi level">
      <button
        type="button"
        role="radio"
        class="tier-card"
        class:selected={selectedLevel === 0}
        aria-checked={selectedLevel === 0}
        onclick={() => onChange(withoutMulti(chosen))}
      >
        <span class="tier-top">
          <span class="tier-name">
            <span class="radio-dot" aria-hidden="true"></span>
            Off
          </span>
        </span>
        <span class="tier-desc">Use only targeted lists or your own rules</span>
      </button>

      {#each multiLists as list, idx (list.id)}
        {@const level = idx + 1}
        {@const isSelected = selectedLevel === level}
        {@const isIncluded = selectedLevel > 0 && level < selectedLevel}
        {@const isPro = list.id === "hagezi-pro"}
        {@const isUltimate = list.id === "hagezi-ultimate"}
        <button
          type="button"
          role="radio"
          class="tier-card"
          class:selected={isSelected}
          class:included={isIncluded}
          aria-checked={isSelected}
          onclick={() => onChange(toggleList(chosen, list.id))}
        >
          <span class="tier-top">
            <span class="tier-name">
              <span class="radio-dot" aria-hidden="true"></span>
              {list.title.replace(/^HaGeZi\s+/i, "")}
            </span>
            <span class="pips" title={`Strength ${level} of ${multiLists.length}`} aria-hidden="true">
              {#each PIPS as p (p)}
                <span class="pip" class:on={p <= level} class:warn={isUltimate && p <= level}></span>
              {/each}
            </span>
          </span>
          <span class="tier-desc">{list.description}</span>
          {#if isPro}
            <span class="tier-foot"><span class="pill accent">Recommended</span></span>
          {:else if isUltimate}
            <span class="tier-foot"><span class="pill busy">May break sites</span></span>
          {:else if isIncluded}
            <span class="tier-foot included-label">✓ Included</span>
          {/if}
        </button>
      {/each}
    </div>

    <div class="meter-row" aria-hidden="true">
      <div class="meter-seg"></div>
      {#each multiLists as list, idx (list.id)}
        {@const level = idx + 1}
        <div
          class="meter-seg"
          class:lit={selectedLevel > 0 && level < selectedLevel}
          class:head={selectedLevel === level && list.id !== "hagezi-ultimate"}
          class:warn={selectedLevel === level && list.id === "hagezi-ultimate"}
        ></div>
      {/each}
    </div>

    <div class="multi-footer">
      <span class="muted">
        {#if !activeMulti}
          No general HaGeZi Multi list selected.
        {:else if includedTitles}
          <strong>{activeMulti.title}</strong> selected — already includes <strong>{includedTitles}</strong>.
        {:else}
          <strong>{activeMulti.title}</strong> selected — lightest tier, minimal breakage.
        {/if}
      </span>
      <span class="muted projects">
        On GitHub:
        {#each projects(multiLists) as project, index (project.url)}{index > 0 ? ", " : ""}<a
            href={project.url}
            onclick={(e) => open(e, project.url)}>{project.name}</a>{/each}
      </span>
    </div>
  </fieldset>

  <!-- Targeted & Other Lists in a clean 2-column tile grid -->
  {#each CHECKBOX_GROUPS as { group, title } (group)}
    {@const lists = store.blockLists.filter((list) => list.group === group)}
    <fieldset>
      <legend>{title}</legend>
      <div class="bl-grid">
        {#each lists as list (list.id)}
          {@const picked = chosen.includes(list.id)}
          {@const listState = stateText(list, picked, Math.max(now, list.updated_at ?? 0))}
          {@const id = `${uid}-${list.id}`}
          {@const showBadge = picked || list.names > 0 || list.downloading || !!list.error}
          <label class="bl-tile" class:picked>
            <input
              type="checkbox"
              checked={picked}
              aria-labelledby={`${id}-title`}
              aria-describedby={`${id}-about ${id}-state`}
              onchange={() => onChange(toggleList(chosen, list.id))}
            />
            <span class="bl-text">
              <span class="bl-top">
                <span id={`${id}-title`} class="bl-title">{list.title}</span>
                {#if showBadge}
                  <small
                    id={`${id}-state`}
                    class="tile-pill {listState.tone} num"
                    title={listState.text}
                  >
                    {list.downloading
                      ? "Updating…"
                      : list.error
                        ? "Error"
                        : list.names > 0
                          ? compactCount(list.names)
                          : "Save to fetch"}
                  </small>
                {:else}
                  <span id={`${id}-state`} class="sr-only">{listState.text}</span>
                {/if}
              </span>
              <small id={`${id}-about`} class="muted">{list.description}</small>
            </span>
          </label>
        {/each}
        {#if group === "other"}
          {#each unknown as id (id)}
            <label class="bl-tile picked">
              <input type="checkbox" checked onchange={() => onChange(toggleList(chosen, id))} />
              <span class="bl-text">
                <span class="bl-top">
                  <span class="bl-title">{id}</span>
                  <small class="tile-pill alert">Unknown</small>
                </span>
              </span>
            </label>
          {/each}
        {/if}
      </div>
      <p class="muted projects">
        On GitHub:
        {#each projects(lists) as project, index (project.url)}{index > 0 ? ", " : ""}<a
            href={project.url}
            onclick={(e) => open(e, project.url)}>{project.name}</a>{/each}
      </p>
    </fieldset>
  {/each}

  {#if error}<span class="field-error" role="alert">{error}</span>{/if}

  <div class="footer">
    <span class="muted">Lists come from GitHub and update daily.</span>
  </div>
  {#if problem}<span class="field-error" role="alert">{problem}</span>{/if}
</section>

<style>
  fieldset {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  legend {
    padding: 0;
    font-weight: 600;
    font-size: 13px;
  }
  .group-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  .group-head-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .group-explain {
    margin: 0;
    font-size: 12px;
  }
  .shield-summary {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 14px 18px;
    padding: 10px 12px;
    border-radius: 9px;
    background: var(--inset);
    border: 1px solid var(--border);
  }
  .shield-stat {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .shield-big {
    font-size: 20px;
    line-height: 1.15;
    letter-spacing: -0.02em;
  }
  .shield-sub {
    font-size: 11.5px;
  }
  .shield-bars {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .shield-stack {
    height: 9px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
    display: flex;
    gap: 2px;
  }
  .shield-seg {
    height: 100%;
    border-radius: 999px;
    transition: width 0.25s ease;
  }
  .shield-legend {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 12px;
    font-size: 11px;
  }
  .shield-legend > span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .tier-cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(126px, 1fr));
    gap: 7px;
  }
  .tier-card {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-start;
    gap: 5px;
    padding: 9px 10px 10px;
    border-radius: 9px;
    border: 1px solid var(--border);
    background: var(--inset);
    color: var(--text);
    text-align: left;
    white-space: normal;
    font-weight: 400;
    transition: border-color 0.12s, background 0.12s, box-shadow 0.12s;
  }
  .tier-card:hover {
    border-color: var(--border-strong);
    background: var(--surface-2);
  }
  .tier-card.included {
    border-color: color-mix(in srgb, var(--accent) 32%, var(--border));
    background: color-mix(in srgb, var(--accent) 5%, var(--inset));
  }
  .tier-card.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .tier-top {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
  }
  .tier-name {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-weight: 600;
    font-size: 12.5px;
  }
  .radio-dot {
    width: 13px;
    height: 13px;
    border-radius: 50%;
    flex: none;
    border: 1.5px solid var(--border-strong);
    display: inline-grid;
    place-items: center;
    background: var(--surface);
  }
  .tier-card.selected .radio-dot {
    border-color: var(--accent);
  }
  .tier-card.selected .radio-dot::after {
    content: "";
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
  }
  .pips {
    display: inline-flex;
    gap: 2px;
    align-items: center;
    flex: none;
  }
  .pip {
    width: 4.5px;
    height: 9px;
    border-radius: 1.5px;
    background: var(--border-strong);
    opacity: 0.45;
  }
  .pip.on {
    background: var(--accent);
    opacity: 1;
  }
  .pip.on.warn {
    background: var(--busy);
  }
  .tier-desc {
    font-size: 11.5px;
    line-height: 1.35;
    color: var(--muted);
  }
  .tier-foot {
    margin-top: auto;
    padding-top: 3px;
  }
  .tier-foot .pill {
    padding: 0 7px;
    font-size: 10px;
  }
  .included-label {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--muted);
  }
  .meter-row {
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 7px;
  }
  .meter-seg {
    height: 4px;
    border-radius: 999px;
    background: var(--surface-2);
    transition: background 0.15s ease, opacity 0.15s ease;
  }
  .meter-seg.lit {
    background: var(--accent);
    opacity: 0.42;
  }
  .meter-seg.head {
    background: var(--accent);
    opacity: 1;
  }
  .meter-seg.warn {
    background: var(--busy);
    opacity: 1;
  }
  .multi-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    font-size: 11.5px;
  }
  .bl-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 7px;
  }
  .bl-tile {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 8px 10px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--inset);
    cursor: pointer;
    transition: border-color 0.12s, background 0.12s;
  }
  .bl-tile:hover {
    border-color: var(--border-strong);
    background: var(--surface-2);
  }
  .bl-tile.picked {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .bl-tile input {
    flex: none;
    min-height: 0;
    margin: 3px 0 0;
    padding: 0;
    accent-color: var(--accent);
  }
  .bl-text {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .bl-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .bl-title {
    font-weight: 600;
    font-size: 12.5px;
  }
  .tile-pill {
    flex: none;
    padding: 0 6px;
    border-radius: 999px;
    font-size: 10.5px;
    font-weight: 600;
    background: var(--surface-2);
    color: var(--muted);
  }
  .tile-pill.ok {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .tile-pill.busy {
    background: var(--busy-soft);
    color: var(--busy);
  }
  .tile-pill.alert {
    background: var(--alert-soft);
    color: var(--alert);
  }
  .list-state {
    color: var(--muted);
    font-size: 11.5px;
    white-space: nowrap;
  }
  .list-state.busy {
    color: var(--busy);
  }
  .list-state.alert {
    color: var(--alert);
  }
  .projects {
    margin: 0;
    font-size: 11.5px;
    overflow-wrap: anywhere;
  }
  .projects a {
    color: var(--accent);
  }
  .footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
  }
</style>
