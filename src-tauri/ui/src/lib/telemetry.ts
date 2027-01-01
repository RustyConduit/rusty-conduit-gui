// Pure ring-buffer helpers for 2-minute live throughput sparklines (no secrets, no I/O).

export const TELEMETRY_MAX_SAMPLES = 60;

export interface RateSample {
  /** Unix time in milliseconds. */
  ts: number;
  /** Download bytes per second (client perspective). */
  downBps: number;
  /** Upload bytes per second (client perspective). */
  upBps: number;
}

export interface TelemetrySeries {
  lastTs: number;
  lastDownBytes: number;
  lastUpBytes: number;
  samples: RateSample[];
}

/**
 * Advances a series with the latest cumulative byte counters.
 * Handles counter resets (service restart) by clamping negative deltas to 0.
 */
export function recordSample(
  previous: TelemetrySeries | undefined,
  downBytes: number,
  upBytes: number,
  nowMs: number,
  maxSamples = TELEMETRY_MAX_SAMPLES,
): TelemetrySeries {
  if (!previous) {
    return {
      lastTs: nowMs,
      lastDownBytes: downBytes,
      lastUpBytes: upBytes,
      samples: [{ ts: nowMs, downBps: 0, upBps: 0 }],
    };
  }
  const dtSec = (nowMs - previous.lastTs) / 1000;
  if (dtSec <= 0.05) return previous;

  const downDelta = Math.max(0, downBytes - previous.lastDownBytes);
  const upDelta = Math.max(0, upBytes - previous.lastUpBytes);
  const next: RateSample = {
    ts: nowMs,
    downBps: downDelta / dtSec,
    upBps: upDelta / dtSec,
  };
  const samples =
    previous.samples.length >= maxSamples
      ? [...previous.samples.slice(previous.samples.length - maxSamples + 1), next]
      : [...previous.samples, next];

  return {
    lastTs: nowMs,
    lastDownBytes: downBytes,
    lastUpBytes: upBytes,
    samples,
  };
}

/** Formats bytes/second cleanly (`0 B/s`, `14.2 KB/s`, `3.8 MB/s`). */
export function formatRate(bytesPerSec: number): string {
  const safe = Number.isFinite(bytesPerSec) && bytesPerSec > 0 ? bytesPerSec : 0;
  const units = ["B/s", "KB/s", "MB/s", "GB/s"];
  let value = safe;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0 ? `${Math.round(value)} ${units[unit]}` : `${value.toFixed(1)} ${units[unit]}`;
}

/** Sums the newest samples across multiple series (aligned from the right). */
export function aggregateSamples(
  seriesList: readonly (readonly RateSample[])[],
  maxSamples = TELEMETRY_MAX_SAMPLES,
): RateSample[] {
  const maxLen = Math.min(
    maxSamples,
    seriesList.reduce((acc, s) => Math.max(acc, s.length), 0),
  );
  if (maxLen === 0) return [];
  const out: RateSample[] = [];
  for (let offset = maxLen - 1; offset >= 0; offset -= 1) {
    let downBps = 0;
    let upBps = 0;
    let ts = 0;
    for (const list of seriesList) {
      const idx = list.length - 1 - offset;
      const sample = idx >= 0 ? list[idx] : undefined;
      if (sample) {
        downBps += sample.downBps;
        upBps += sample.upBps;
        if (sample.ts > ts) ts = sample.ts;
      }
    }
    out.push({ ts, downBps, upBps });
  }
  return out;
}
