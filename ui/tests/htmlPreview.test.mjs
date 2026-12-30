import test from "node:test";
import assert from "node:assert/strict";
import { isHtmlFile, liveHtmlDraft, normalizeHtmlPreviewMode } from "../src/lib/htmlPreview.ts";

test("detects html and htm filenames case-insensitively", () => {
  for (const name of ["index.html", "PAGE.HTML", "legacy.htm", "Report.HTM", "nested.min.html"]) {
    assert.equal(isHtmlFile(name), true, name);
  }
  for (const name of ["html", "index.html.bak", "app.vue", "style.css", "script.js", "icon.svg", "notes.md", ""]) {
    assert.equal(isHtmlFile(name), false, name);
  }
});

test("normalizes valid html preview modes and rejects invalid or empty selections", () => {
  assert.equal(normalizeHtmlPreviewMode("code"), "code");
  assert.equal(normalizeHtmlPreviewMode("split"), "split");
  assert.equal(normalizeHtmlPreviewMode("preview"), "preview");
  for (const bad of ["", null, undefined, "diff", 123, ["preview"]]) {
    assert.equal(normalizeHtmlPreviewMode(bad), null);
  }
});

test("returns live draft html only while file has unsaved changes", () => {
  assert.equal(liveHtmlDraft(true, "<h1>Halo</h1>"), "<h1>Halo</h1>");
  assert.equal(liveHtmlDraft(true, ""), "");
  assert.equal(liveHtmlDraft(false, "<h1>Halo</h1>"), null);
  assert.equal(liveHtmlDraft(true, null), null);
  assert.equal(liveHtmlDraft(true, undefined), null);
});
