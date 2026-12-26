<script lang="ts">
  import { api } from "../api";
  import { listName } from "../blockLists";
  import { store } from "../stores.svelte";
  import type { BlockedHost, ProxyId } from "../types";
  import RecentHosts from "./RecentHosts.svelte";

  interface Props {
    proxyId: ProxyId;
    /** The Filter tab is the open one. */
    visible: boolean;
    running: boolean;
    /** Adds the exception to the draft. Returns false when it was there already. */
    onAllow: (host: string, includeSubdomains: boolean) => boolean;
  }

  let { proxyId, visible, running, onAllow }: Props = $props();
</script>

{#key proxyId}
  <RecentHosts
    title="Recently blocked"
    empty="Nothing blocked since the app started."
    lastSeenTitle="Last blocked"
    {proxyId}
    {visible}
    {running}
    load={api.getBlockedHosts}
    clear={api.clearBlockedHosts}
    action="Allow"
    onPick={onAllow}
    addedNote="Added. Save to apply."
    presentNote="Already in your exceptions."
  >
    {#snippet detail(entry: BlockedHost)}
      {entry.lists.map((list) => listName(list, store.blockLists)).join(", ")}
    {/snippet}
  </RecentHosts>
{/key}
