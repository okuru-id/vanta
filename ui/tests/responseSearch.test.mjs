import { test } from "node:test";
import assert from "node:assert/strict";
import { literalSearch, renderSearchText, textMatches } from "../src/lib/responseSearch.ts";

test("finds repeated literal matches without changing offsets or case", () => {
  const text = "😀 [A+B] dan [a+b]";
  const pattern = literalSearch("[a+b]");
  const matches = textMatches(text, pattern);
  assert.deepEqual(matches.map(({ start, end }) => text.slice(start, end)), ["[A+B]", "[a+b]"]);
  assert.equal(matches[0].start, 3);
  assert.deepEqual(textMatches("A B", pattern), []);
});

test("preserves one match across differently formatted text segments", () => {
  const search = { matches: textMatches("before bold link after", literalSearch("bold link")), activeStart: 7 };
  const first = renderSearchText("before bold", 0, search);
  const second = renderSearchText(" link after", 11, search);

  assert.equal(first[0], "before ");
  assert.equal(first[1].children, "bold");
  assert.equal(second[0].children, " link");
  assert.equal(first[1].props["data-chat-match"], second[0].props["data-chat-match"]);
  assert.equal(second[0].props["data-active"], "");
  assert.equal(second[1], " after");
  assert.equal(renderSearchText("after", 17, search), "after");
});
