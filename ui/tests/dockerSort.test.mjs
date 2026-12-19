import { test } from "node:test";
import assert from "node:assert/strict";
import { sortDockerRows } from "../src/lib/dockerSort.ts";

const rows = [
  { name: "app10", port: "443 → 443", cells: ["10%", "900MiB / 1GiB", "1kB / 2MB", "0B / 2GB", "12"] },
  { name: "app2", port: "8080 → 80", cells: ["2%", "1GiB / 8GiB", "900kB / 1kB", "4MB / 0B", "2"] },
];
test("natural names and ports, missing mappings last in both directions", () => {
  const empty = { name: "none", cells: [] };
  const data = [empty, ...rows];
  assert.equal(sortDockerRows(data, "list", 0, false)[0].name, "app2");
  assert.deepEqual(sortDockerRows(data, "list", 3, false), [...rows, empty]);
  assert.deepEqual(sortDockerRows(data, "list", 3, true), [rows[1], rows[0], empty]);
  assert.equal(data[0], empty);
});
test("numeric stats use memory consumed and total I/O", () => {
  assert.deepEqual([1,2,3,4,5].map(i => sortDockerRows(rows, "stats", i, true)[0].name),
    ["app10", "app2", "app10", "app10", "app10"]);
});
test("image size and creation date honor units and timezone", () => {
  const data = [
    {name:"a", cells:["tag","900MB","a day ago"], created:"2026-12-01 09:00:00 +0700 WIB"},
    {name:"b", cells:["tag","1.2GB","a day ago"], created:"2026-12-01 03:00:00.123456 +0000 UTC"},
  ];
  for (const column of [2,3]) assert.equal(sortDockerRows(data, "images", column, true)[0].name, "b");
});
