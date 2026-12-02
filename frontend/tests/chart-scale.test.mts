import assert from "node:assert/strict";
import { test } from "node:test";
import {
  buildLineSegments,
  formatAxisTicks,
  formatCompactAxis,
  formatTimeTick,
  nearestBucketIndex,
  nearestTimeIndex,
  niceScale,
  pickTickIndices,
  timeWindowFraction,
  timeWindowTicks,
  placeAxisTicks,
} from "../src/lib/chart-scale.ts";

test("niceScale produces readable rounded bounds for flat, positive, integer and diverging series", () => {
  const rate = niceScale([0.4, 3.2, 7.6], { zeroFloor: true });
  assert.equal(rate.min, 0);
  assert.ok(rate.max >= 7.6);
  assert.equal(rate.ticks[0], 0);
  assert.ok(rate.ticks.length >= 4 && rate.ticks.length <= 7);

  const flatLevel = niceScale([110, 110, 110], { integer: true });
  assert.deepEqual(flatLevel.ticks, [109, 110, 111]);

  const gold = niceScale([945_200_000, 962_100_000, 980_400_000]);
  assert.ok(gold.min <= 945_200_000 && gold.min >= 900_000_000);
  assert.ok(gold.max >= 980_400_000);

  const diverging = niceScale([-12_000_000, 4_000_000, 18_500_000], { includeZero: true });
  assert.ok(diverging.min <= -12_000_000);
  assert.ok(diverging.max >= 18_500_000);
  assert.ok(diverging.ticks.includes(0));

  const zeros = niceScale([0, 0], { zeroFloor: true, integer: true });
  assert.equal(zeros.min, 0);
  assert.ok(zeros.max > 0);
});

test("buildLineSegments splits missing gaps and preserves isolated points", () => {
  const geometry = buildLineSegments(
    [
      { x: 10, y: 40 },
      { x: 20, y: null },
      { x: 30, y: 20 },
      { x: 40, y: 15 },
      { x: 50, y: null },
      { x: 60, y: 30 },
    ],
    100,
  );
  assert.equal(geometry.lines.length, 1);
  assert.equal(geometry.lines[0], "M30.0,20.0 L40.0,15.0");
  assert.equal(geometry.areas[0], "M30.0,20.0 L40.0,15.0 L40.0,100.0 L30.0,100.0 Z");
  assert.deepEqual(geometry.isolated, [
    { x: 10, y: 40 },
    { x: 60, y: 30 },
  ]);
});

test("timed charts space subsecond observations and preserve their full time window", () => {
  const samples = [{ at: -7000 }, { at: -750 }, { at: -500 }, { at: -500 }, { at: 0 }];
  const start = -30_000;
  const end = 0;
  assert.deepEqual(timeWindowTicks(start, end, 4), [-30_000, -20_000, -10_000, 0]);
  assert.equal(timeWindowFraction(start, start, end), 0);
  assert.equal(timeWindowFraction(end, start, end), 1);
  assert.equal(timeWindowFraction(samples[1].at, start, end), 0.975);
  assert.equal(nearestTimeIndex(samples, -6900), 0);
  assert.equal(nearestTimeIndex(samples, -700), 1);
  assert.equal(nearestTimeIndex(samples, -500), 3);
  assert.equal(nearestTimeIndex(samples, 0), 4);
});

test("line geometry stays disconnected over missing readings and keeps the first observed point after a gap", () => {
  const geometry = buildLineSegments([
    { x: 10, y: 40 },
    { x: 155, y: 20, breakBefore: true },
    { x: 158, y: 10 },
    { x: 160, y: 100 },
  ], 100);
  assert.deepEqual(geometry.isolated, [{ x: 10, y: 40 }]);
  assert.deepEqual(geometry.lines, ["M155.0,20.0 L158.0,10.0 L160.0,100.0"]);
});

test("tick selection, compact formatting, time ticks and nearest bucket mapping stay bounded", () => {
  assert.deepEqual(pickTickIndices(0, 5), []);
  assert.deepEqual(pickTickIndices(3, 5), [0, 1, 2]);
  const picked = pickTickIndices(96, 5);
  assert.equal(picked[0], 0);
  assert.equal(picked.at(-1), 95);
  assert.equal(picked.length, 5);

  assert.equal(formatCompactAxis(980_500_000, "en", "number"), "980.5M");
  assert.equal(formatCompactAxis(12_500, "en", "signed"), "+12.5K");
  assert.equal(formatCompactAxis(-4_200, "en", "signed"), "-4,200");
  assert.equal(formatCompactAxis(4.5, "en", "percent"), "4.5%");
  assert.equal(formatCompactAxis(42, "en", "ms"), "42 ms");

  const shortTick = formatTimeTick(1764547200, 24 * 3600, "en", "UTC");
  assert.ok(shortTick.includes("00"));
  const longTick = formatTimeTick(1764547200, 7 * 86400, "en", "UTC");
  assert.ok(longTick.includes("Dec") || longTick.includes("1"));

  assert.equal(nearestBucketIndex(0, 50, 400, 10), 0);
  assert.equal(nearestBucketIndex(250, 50, 400, 11), 5);
  assert.equal(nearestBucketIndex(999, 50, 400, 10), 9);
});

test("formatAxisTicks increases compact precision when adjacent ticks would collide", () => {
  const ticks = [1_400_000_000, 1_420_000_000, 1_440_000_000, 1_460_000_000, 1_480_000_000];
  const labels = formatAxisTicks(ticks, "en", "number");
  assert.equal(new Set(labels).size, ticks.length);
  assert.deepEqual(labels, ["1.4B", "1.42B", "1.44B", "1.46B", "1.48B"]);
});

test("placeAxisTicks drops intermediate labels that would collide with adjacent ticks", () => {
  const placed = placeAxisTicks(
    [0, 1, 2, 3, 4],
    (i) => 40 + i * 45,
    (i) => `0${i}:36 AM`,
  );
  assert.equal(placed[0].index, 0);
  assert.equal(placed.at(-1)?.index, 4);
  assert.ok(placed.length < 5);
  assert.ok(!placed.some((t) => t.index === 1));
});
