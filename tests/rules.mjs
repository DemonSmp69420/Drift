import { test } from "node:test";
import assert from "node:assert/strict";
import {
  aspectMatches,
  automatic,
  recent,
  reorder,
  timeLabel,
  taskKey,
} from "../src/rules.ts";

test("Workshop ratios and missing metadata", () => {
  assert.ok(aspectMatches(["Video", "1920 x 1080"], "16:9"));
  assert.ok(aspectMatches(["Ultrawide 3440 × 1440"], "wide"));
  assert.ok(aspectMatches(["Portrait 1080 x 1920"], "portrait"));
  assert.ok(aspectMatches(["1920x1200"], "16:10"));
  assert.equal(aspectMatches(["Dynamic resolution"], "portrait"), false);
  assert.equal(aspectMatches(undefined, "16:9"), false);
  assert.equal(aspectMatches(undefined, ""), true);
});
test("automatic playback skips third-party web projects", () => {
  const web = { id: "Orbit", author: "Drift", app: 0, kind: "Web" };
  assert.ok(automatic(web));
  assert.ok(!automatic({ ...web, app: 431960 }));
  assert.ok(!automatic({ ...web, id: "imported" }));
  assert.ok(automatic({ ...web, kind: "Video", app: 431960 }));
});
test("playlist order, removal and bounds", () => {
  const ids = ["A", "B", "C"];
  assert.deepEqual(reorder(ids, 0, 1), ["B", "A", "C"]);
  assert.deepEqual(reorder(ids, 1, 0), ["A", "C"]);
  assert.deepEqual(reorder(ids, 0, -1), ids);
  assert.deepEqual(reorder(ids, 2, 1), ids);
  assert.deepEqual(ids, ["A", "B", "C"]);
});
test("schedule formats local minutes", () => {
  assert.equal(timeLabel(0), "00:00");
  assert.equal(timeLabel(435), "07:15");
  assert.equal(timeLabel(1439), "23:59");
});
test("queued keys normalize Windows paths and preserve Workshop IDs", () => {
  assert.equal(
    taskKey(undefined, "D:/Files/Sunset.mp4"),
    taskKey(undefined, "d:\\files\\sunset.mp4"),
  );
  assert.equal(
    taskKey("18446744073709551614", "unused"),
    "18446744073709551614",
  );
});
test("history skips missing and duplicate entries", () => {
  assert.deepEqual(
    recent(["B", "missing", "A", "B"], [{ id: "A" }, { id: "B" }]),
    [{ id: "B" }, { id: "A" }],
  );
});
