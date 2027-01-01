<script lang="ts">
  import { api } from "../api";
  import { primaryTarget, targetColor } from "../colors";
  import { formatTargetLabel, ruleLabelText } from "../routingRows";
  import { store } from "../stores.svelte";
  import type { ProxyId, RoutedHost, UpstreamProfile } from "../types";
  import RecentHosts from "./RecentHosts.svelte";

  interface Props {
    proxyId: ProxyId;
    profiles: UpstreamProfile[];
    /** The Routing tab is the open one. */
    visible: boolean;
    running: boolean;
    /** Adds the rule to the draft and focuses it. Returns false when it was there already. */
    onAddRule: (host: string, includeSubdomains: boolean) => boolean;
  }

  let { proxyId, profiles, visible, running, onAddRule }: Props = $props();
  const tunnels = $derived(store.tunnels.map((t) => t.profile));
</script>

{#key proxyId}
  <RecentHosts
    title="Recently routed"
    empty="Nothing routed since the app started."
    lastSeenTitle="Last routed"
    {proxyId}
    {visible}
    {running}
    load={api.getRoutedHosts}
    clear={api.clearRoutedHosts}
    action="Add rule"
    onPick={onAddRule}
    refocus={false}
    addedNote="Added as the first rule. Pick its profile, then save."
    presentNote="This site has a rule already."
  >
    {#snippet detail(entry: RoutedHost)}
      <span class="routed-detail">
        <span>{ruleLabelText(entry.rule)}</span>
        <span aria-hidden="true">·</span>
        <span class="swatch" style:background={targetColor(primaryTarget(entry.targets), profiles)} aria-hidden="true"></span>
        <span>{formatTargetLabel(entry.targets, tunnels, profiles)}</span>
      </span>
    {/snippet}
  </RecentHosts>
{/key}

<style>
  .routed-detail {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
</style>
