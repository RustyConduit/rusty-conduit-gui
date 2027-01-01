import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { aggregateSamples, formatRate, recordSample } from "./telemetry.ts";

describe("telemetry", () => {
  test("initializes with zero rate and computes delta rates on subsequent ticks", () => {
    const s1 = recordSample(undefined, 1000, 500, 10_000);
    assert.equal(s1.samples.length, 1);
    assert.equal(s1.samples[0]?.downBps, 0);

    const s2 = recordSample(s1, 5000, 1500, 12_000);
    assert.equal(s2.samples.length, 2);
    assert.equal(s2.samples[1]?.downBps, 2000);
    assert.equal(s2.samples[1]?.upBps, 500);
  });

  test("clamps negative deltas to zero after a restart", () => {
    const s1 = recordSample(undefined, 10_000, 5_000, 10_000);
    const s2 = recordSample(s1, 200, 100, 12_000);
    assert.equal(s2.samples[1]?.downBps, 0);
    assert.equal(s2.samples[1]?.upBps, 0);
  });

  test("bounds history to maxSamples", () => {
    let s = recordSample(undefined, 0, 0, 0, 3);
    for (let i = 1; i <= 5; i += 1) {
      s = recordSample(s, i * 1000, i * 500, i * 2000, 3);
    }
    assert.equal(s.samples.length, 3);
    assert.equal(s.samples[2]?.ts, 10_000);
  });

  test("aggregates multiple series aligned at the newest sample", () => {
    const a = [
      { ts: 1000, downBps: 10, upBps: 5 },
      { ts: 3000, downBps: 20, upBps: 10 },
    ];
    const b = [{ ts: 3000, downBps: 30, upBps: 15 }];
    const agg = aggregateSamples([a, b]);
    assert.equal(agg.length, 2);
    assert.equal(agg[0]?.downBps, 10);
    assert.equal(agg[1]?.downBps, 50);
    assert.equal(agg[1]?.upBps, 25);
  });

  test("formats throughput rates cleanly", () => {
    assert.equal(formatRate(0), "0 B/s");
    assert.equal(formatRate(512), "512 B/s");
    assert.equal(formatRate(2048), "2.0 KB/s");
    assert.equal(formatRate(2.5 * 1024 * 1024), "2.5 MB/s");
  });
});
