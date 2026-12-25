<script lang="ts">
  import { errorMessage, openExternal } from "../api";
  import { BLOCK_LIST_IDS, isMultiList, stateText, toggleList, withoutMulti } from "../blockLists";
  import { store } from "../stores.svelte";
  import type { BlockListGroup, BlockListView } from "../types";

  interface Props {
    chosen: readonly string[];
    /** Why these lists cannot be saved. */
    error?: string;
    onChange: (chosen: string[]) => void;
  }

  let { chosen, error, onChange }: Props = $props();

  const GROUPS: { group: BlockListGroup; title: string; hint?: string }[] = [
    { group: "hagezi_multi", title: "HaGeZi Multi", hint: "Pick one" },
    { group: "hagezi_targeted", title: "HaGeZi Targeted" },
    { group: "other", title: "Other lists" },
  ];

  const uid = $props.id();

  let now = $state(Date.now() / 1000);
  let problem = $state<string | null>(null);

  const inUse = $derived(store.blockLists.some((list) => list.in_use));
  /** Ids from a newer version or an edited config: shown so that they can be removed. */
  const unknown = $derived([...new Set(chosen.filter((id) => !BLOCK_LIST_IDS.includes(id)))]);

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
</script>

{#snippet row(list: BlockListView)}
  {@const picked = chosen.includes(list.id)}
  {@const listState = stateText(list, picked, Math.max(now, list.updated_at ?? 0))}
  {@const id = `${uid}-${list.id}`}
  <label class="list-row">
    <input
      type={isMultiList(list.id) ? "radio" : "checkbox"}
      name={isMultiList(list.id) ? `${uid}-multi` : undefined}
      checked={picked}
      aria-labelledby={`${id}-title`}
      aria-describedby={`${id}-about ${id}-state`}
      onchange={() => onChange(toggleList(chosen, list.id))}
    />
    <span class="list-text">
      <span id={`${id}-title`}>{list.title}</span>
      <small id={`${id}-about`} class="muted">{list.description}</small>
    </span>
    <small id={`${id}-state`} class="list-state {listState.tone}">{listState.text}</small>
  </label>
{/snippet}

<section class="card" aria-labelledby={`${uid}-heading`}>
  <h2 id={`${uid}-heading`}>Blocklists</h2>

  {#each GROUPS as { group, title, hint } (group)}
    {@const lists = store.blockLists.filter((list) => list.group === group)}
    <fieldset>
      <legend>{title}{#if hint}<small class="muted">{hint}</small>{/if}</legend>
      {#if group === "hagezi_multi"}
        <label class="list-row">
          <input
            type="radio"
            name={`${uid}-multi`}
            checked={!chosen.some(isMultiList)}
            onchange={() => onChange(withoutMulti(chosen))}
          />
          <span class="list-text">None</span>
        </label>
      {/if}
      {#each lists as list (list.id)}
        {@render row(list)}
      {/each}
      {#if group === "other"}
        {#each unknown as id (id)}
          <label class="list-row">
            <input type="checkbox" checked onchange={() => onChange(toggleList(chosen, id))} />
            <span class="list-text">{id}</span>
            <small class="list-state alert">Unknown list</small>
          </label>
        {/each}
      {/if}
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
    <button
      type="button"
      disabled={!inUse || store.updatingBlockLists}
      title={inUse ? undefined : "No saved Proxy uses a list yet. Pick one and save."}
      onclick={update}
    >
      {store.updatingBlockLists ? "Updating…" : "Update now"}
    </button>
  </div>
  {#if problem}<span class="field-error" role="alert">{problem}</span>{/if}
</section>

<style>
  fieldset {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    padding: 0 0 2px;
    font-weight: 600;
  }
  legend small {
    margin-left: 4px;
    font-weight: 400;
  }
  .list-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 4px 6px;
    border-radius: 5px;
    cursor: pointer;
  }
  .list-row:hover {
    background: var(--surface-2);
  }
  .list-row input {
    flex: none;
    min-height: 0;
    align-self: flex-start;
    margin: 3px 0 0;
    padding: 0;
  }
  .list-text {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .list-state {
    flex: none;
    max-width: 50%;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    text-align: right;
    overflow-wrap: anywhere;
  }
  .list-state.busy {
    color: var(--busy);
  }
  .list-state.alert {
    color: var(--alert);
  }
  .projects {
    margin: 2px 0 0;
    padding: 0 6px;
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
</style>
