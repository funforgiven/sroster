import assert from "node:assert/strict";
import { test } from "node:test";
import {
  buildLineSegments,
  formatCompactAxis,
  formatTimeTick,
  nearestBucketIndex,
  niceScale,
  pickTickIndices,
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
