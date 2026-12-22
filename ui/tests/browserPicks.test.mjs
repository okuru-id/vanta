import assert from "node:assert/strict";
import test from "node:test";
import { PICKS, formatPick, historyPickChips, splitPicks } from "../src/lib/browserPicks.ts";

const pick = {
  label: "Drawing @ 12,20", url: "https://example.org/", kind: "freehand drawing by user on the page",
  rect: "x=12 y=20 300x100", selector: "body > div", text: "[shapes: rect]",
  html: "<div>\n- Hello\n</div>", style: "display: flex",
};
const message = (...items) => `cek${PICKS}\n${items.map(formatPick).join("\n")}\n</browser-elements>`;

test("preview retains drawing coordinates and multiline markup even without an image", () => {
  const text = message(pick);
  assert.equal(splitPicks(text).text, "cek");
  assert.deepEqual(historyPickChips({ text })[0].pick, pick);
});

test("grouped preview uses the details belonging to the available screenshot", () => {
  const second = { ...pick, selector: "body > main" };
  const text = message(pick, second, { ...pick, label: "Region" });
  const chips = historyPickChips({ text, picks: ["", "drawing", "region"], pickIndex: "raw" });
  assert.equal(chips[0].count, 2);
  assert.equal(chips[0].image, "drawing");
  assert.deepEqual(chips[0].pick, second);
  assert.equal(historyPickChips({ text, picks: ["drawing", "region"] })[1].image, "region");
});
