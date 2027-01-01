<script lang="ts">
  import { targetColor } from "../colors";
  import { clientTraffic } from "../format";
  import { formatTargetLabel, type TunnelLike } from "../routingRows";
  import type { ProxyTrafficSnapshot, UpstreamProfile } from "../types";

  interface Props {
    counters: Record<string, ProxyTrafficSnapshot>;
    tunnels: readonly TunnelLike[];
    profiles: readonly UpstreamProfile[];
  }

  let { counters, tunnels, profiles }: Props = $props();

  const entries = $derived.by(() => {
    const items = Object.entries(counters)
      .map(([name, counter]) => ({
        name,
        label: formatTargetLabel(name, tunnels, profiles),
        color: targetColor(name, profiles),
        counter,
        weight: counter.hits > 0 ? counter.hits : counter.bytes_in + counter.bytes_out,
      }))
      .sort((a, b) => b.counter.hits - a.counter.hits || b.weight - a.weight);
    const total = items.reduce((sum, item) => sum + Math.max(0, item.weight), 0);
    return items.map((item) => ({
      ...item,
      pct: total > 0 ? (item.weight / total) * 100 : items.length > 0 ? 100 / items.length : 0,
    }));
  });
</script>

{#if entries.length > 0}
  <div class="dist-wrap" aria-label="Traffic by profile">
    <div class="dist-bar" role="img" aria-label="Traffic distribution across profiles">
      {#each entries as item (item.name)}
        {@const t = clientTraffic(item.counter)}
        <div
          class="dist-seg"
          style:width={`${Math.max(item.pct, 3)}%`}
          style:background={item.color}
          title={`${item.label}: ${item.counter.active} active · ${item.counter.hits} hits · ↓${t.down} ↑${t.up}`}
        ></div>
      {/each}
    </div>
    <ul class="dist-legend num">
      {#each entries as item (item.name)}
        {@const t = clientTraffic(item.counter)}
        <li title={`${item.label}: ${item.counter.active} active · ↓${t.down} ↑${t.up}`}>
          <span class="swatch" style:background={item.color} aria-hidden="true"></span>
          <strong>{item.label}</strong>
          <span class="muted">{item.counter.hits} {item.counter.hits === 1 ? "hit" : "hits"}</span>
          {#if item.counter.active > 0}
            <span class="active-tag">{item.counter.active} active</span>
          {/if}
        </li>
      {/each}
    </ul>
  </div>
{/if}

<style>
  .dist-wrap {
    flex: 1 1 220px;
    min-width: 180px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .dist-bar {
    height: 7px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
    display: flex;
    gap: 2px;
  }
  .dist-seg {
    height: 100%;
    border-radius: 999px;
    transition: width 0.25s ease;
  }
  .dist-legend {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 12px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 11px;
  }
  .dist-legend li {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
  }
  .active-tag {
    padding: 0 5px;
    border-radius: 999px;
    background: var(--ok-soft);
    color: var(--ok);
    font-size: 10px;
    font-weight: 600;
  }
</style>
