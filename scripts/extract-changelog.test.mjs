import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { extractChangelog } from "./extract-changelog.mjs";

const SAMPLE = `# Changelog

## [0.2.0] - 2026-12-12

### Ditambahkan
- Fitur A

## [0.1.9] - 2026-12-11

### Diperbaiki
- Bug B

---

> Catatan lama

[0.2.0]: https://github.com/okuru-id/vanta/compare/v0.1.9...v0.2.0
[0.1.9]: https://github.com/okuru-id/vanta/compare/v0.1.8...v0.1.9
`;

test("extracts release notes by tag with v prefix and appends compare link", () => {
  const result = extractChangelog(SAMPLE, "v0.2.0");
  assert.equal(
    result,
    "### Ditambahkan\n- Fitur A\n\n**Full Changelog**: https://github.com/okuru-id/vanta/compare/v0.1.9...v0.2.0\n",
  );
});

test("stops at horizontal rule and excludes footer notes for oldest entry", () => {
  const result = extractChangelog(SAMPLE, "0.1.9");
  assert.equal(
    result,
    "### Diperbaiki\n- Bug B\n\n**Full Changelog**: https://github.com/okuru-id/vanta/compare/v0.1.8...v0.1.9\n",
  );
});

test("returns null when version is missing or empty", () => {
  assert.equal(extractChangelog(SAMPLE, "v0.9.9"), null);
  assert.equal(extractChangelog("## [0.3.0] - 2026-12-13\n\n## [0.2.0]\n- ok\n", "v0.3.0"), null);
});

test("extracts current CHANGELOG.md sections cleanly", () => {
  const changelog = readFileSync(new URL("../CHANGELOG.md", import.meta.url), "utf8");
  const notes38 = extractChangelog(changelog, "v0.1.38");
  const notes37 = extractChangelog(changelog, "v0.1.37");
  assert.ok(notes38?.includes("Lazy load riwayat chat"));
  assert.ok(notes38?.includes("compare/v0.1.37...v0.1.38"));
  assert.ok(notes37?.includes("Markdown GFM penuh"));
  assert.ok(notes37?.includes("compare/v0.1.36...v0.1.37"));
});
