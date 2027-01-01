<script lang="ts">
  import { formatRate, type RateSample } from "../telemetry";

  interface Props {
    samples: readonly RateSample[];
    width?: number;
    height?: number;
    fluid?: boolean;
    downColor?: string;
    upColor?: string;
    label?: string;
  }

  let {
    samples,
    width = 148,
    height = 32,
    fluid = false,
    downColor = "var(--accent)",
    upColor = "var(--ssh)",
    label = "Live throughput over the last 2 minutes",
  }: Props = $props();

  const uid = $props.id();
  let hoverIdx = $state<number | null>(null);

  const padded = $derived.by<readonly RateSample[]>(() => {
    if (samples.length >= 2) return samples;
    const only = samples[0] ?? { ts: Date.now(), downBps: 0, upBps: 0 };
    return [only, only];
  });

  const latest = $derived(padded[padded.length - 1] ?? { ts: 0, downBps: 0, upBps: 0 });
  const peak = $derived(
    Math.max(
      128,
      ...padded.map((s) => Math.max(s.downBps, s.upBps)),
    ) * 1.15,
  );

  const coords = $derived.by(() => {
    const n = padded.length;
    const innerH = Math.max(4, height - 4);
    const down: [number, number][] = [];
    const up: [number, number][] = [];
    for (let i = 0; i < n; i += 1) {
      const s = padded[i]!;
      const x = n === 1 ? width : (i / (n - 1)) * width;
      down.push([x, height - (s.downBps / peak) * innerH - 2]);
      up.push([x, height - (s.upBps / peak) * innerH - 2]);
    }
    return { down, up };
  });

  const linePath = (pts: readonly [number, number][]) =>
    pts.map(([x, y], i) => `${i === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`).join(" ");

  const downLine = $derived(linePath(coords.down));
  const downArea = $derived(`${downLine} L${width},${height} L0,${height} Z`);
  const upLine = $derived(linePath(coords.up));

  const hovered = $derived(
    hoverIdx !== null && hoverIdx >= 0 && hoverIdx < padded.length
      ? {
          sample: padded[hoverIdx]!,
          x: coords.down[hoverIdx]?.[0] ?? 0,
          y: coords.down[hoverIdx]?.[1] ?? height - 2,
          secsAgo: Math.max(0, Math.round((latest.ts - (padded[hoverIdx]?.ts ?? latest.ts)) / 1000)),
        }
      : null,
  );

  function onPointerMove(event: PointerEvent) {
    const svg = event.currentTarget as SVGSVGElement;
    const rect = svg.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
    hoverIdx = Math.round(ratio * (padded.length - 1));
  }
</script>

<div class="spark-box" class:fluid>
  <div class="spark-meta num">
    <span class="spark-down" style:color={downColor}>↓ {formatRate(hovered ? hovered.sample.downBps : latest.downBps)}</span>
    <span class="spark-up" style:color={upColor}>↑ {formatRate(hovered ? hovered.sample.upBps : latest.upBps)}</span>
  </div>
  <svg
    class="spark-svg"
    width={fluid ? undefined : width}
    {height}
    viewBox={`0 0 ${width} ${height}`}
    preserveAspectRatio="none"
    role="img"
    aria-label={`${label}: download ${formatRate(latest.downBps)}, upload ${formatRate(latest.upBps)}`}
    onpointermove={onPointerMove}
    onpointerleave={() => (hoverIdx = null)}
  >
    <defs>
      <linearGradient id={`${uid}-grad`} x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color={downColor} stop-opacity="0.32" />
        <stop offset="100%" stop-color={downColor} stop-opacity="0.02" />
      </linearGradient>
    </defs>
    <line x1="0" y1={height - 1.5} x2={width} y2={height - 1.5} stroke="var(--border)" stroke-width="1" vector-effect="non-scaling-stroke" />
    <path d={downArea} fill={`url(#${uid}-grad)`} />
    <path d={downLine} fill="none" stroke={downColor} stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
    <path d={upLine} fill="none" stroke={upColor} stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" opacity="0.85" vector-effect="non-scaling-stroke" />
    {#if hovered}
      <line x1={hovered.x} y1="0" x2={hovered.x} y2={height} stroke="var(--muted)" stroke-width="1" stroke-dasharray="2 2" vector-effect="non-scaling-stroke" />
      <circle cx={hovered.x} cy={hovered.y} r="2.8" fill={downColor} />
    {/if}
  </svg>
  {#if hovered}
    <div class="spark-tip num" aria-hidden="true">
      {hovered.secsAgo === 0 ? "now" : `-${hovered.secsAgo}s`} · ↓ {formatRate(hovered.sample.downBps)} ↑ {formatRate(hovered.sample.upBps)}
    </div>
  {/if}
</div>

<style>
  .spark-box {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: 4px 10px;
    border-radius: 8px;
    background: var(--surface);
    border: 1px solid var(--border);
    flex: none;
    max-width: 100%;
    min-width: 0;
  }
  .spark-box.fluid {
    display: flex;
    width: 100%;
    padding: 5px 9px;
    gap: 8px;
  }
  .spark-meta {
    display: flex;
    flex-direction: column;
    gap: 1px;
    font-size: 11px;
    line-height: 1.25;
    min-width: 64px;
    flex: none;
  }
  .spark-down,
  .spark-up {
    font-weight: 600;
    white-space: nowrap;
  }
  .spark-svg {
    display: block;
    cursor: crosshair;
    flex: none;
  }
  .spark-box.fluid .spark-svg {
    flex: 1 1 0;
    min-width: 48px;
    width: 100%;
  }
  .spark-tip {
    position: absolute;
    bottom: calc(100% + 6px);
    left: 50%;
    transform: translateX(-50%);
    padding: 3px 8px;
    border-radius: 6px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: var(--shadow);
    font-size: 11px;
    color: var(--text);
    white-space: nowrap;
    pointer-events: none;
    z-index: 30;
  }
</style>
