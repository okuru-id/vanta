import test from "node:test";
import assert from "node:assert/strict";
import { compareSortValues, sortRows, useTableSort } from "../src/lib/tableSort.ts";

test("sorts strings naturally and keeps empty/missing values last in both directions", () => {
  const rows = [
    { name: "server-10", tag: "" },
    { name: "server-2", tag: "ops" },
    { name: "server-1", tag: "db" },
    { name: "server-3", tag: null },
  ];

  assert.deepEqual(
    sortRows(rows, r => r.name, false).map(r => r.name),
    ["server-1", "server-2", "server-3", "server-10"],
  );
  assert.deepEqual(
    sortRows(rows, r => r.name, true).map(r => r.name),
    ["server-10", "server-3", "server-2", "server-1"],
  );
  assert.deepEqual(
    sortRows(rows, r => r.tag, false, { tieBreaker: (a, b) => compareSortValues(a.name, b.name) }).map(r => r.name),
    ["server-1", "server-2", "server-3", "server-10"],
  );
  assert.deepEqual(
    sortRows(rows, r => r.tag, true, { tieBreaker: (a, b) => compareSortValues(a.name, b.name) }).map(r => r.name),
    ["server-2", "server-1", "server-3", "server-10"],
  );
  // Does not mutate input array.
  assert.equal(rows[0].name, "server-10");
});

test("sorts numeric timestamps and ranks with NaN/null last", () => {
  const rows = [
    { id: "never", updated: null },
    { id: "old", updated: 100 },
    { id: "new", updated: 300 },
    { id: "mid", updated: 200 },
    { id: "bad", updated: Number.NaN },
  ];

  assert.deepEqual(
    sortRows(rows, r => r.updated, true).map(r => r.id),
    ["new", "mid", "old", "never", "bad"],
  );
  assert.deepEqual(
    sortRows(rows, r => r.updated, false).map(r => r.id),
    ["old", "mid", "new", "never", "bad"],
  );
});

test("preserves group ordering while sorting items within each group", () => {
  const rows = [
    { name: "Zebra", group: "Prod" },
    { name: "Alpha", group: "Prod" },
    { name: "Ungrouped-B", group: "" },
    { name: "Beta", group: "Dev" },
    { name: "Ungrouped-A", group: "" },
  ];
  const groupOrder = (r) => (r.group ? "0" + r.group.toLowerCase() : "1");

  assert.deepEqual(
    sortRows(rows, r => r.name, false, { group: groupOrder }).map(r => r.name),
    ["Beta", "Alpha", "Zebra", "Ungrouped-A", "Ungrouped-B"],
  );
  assert.deepEqual(
    sortRows(rows, r => r.name, true, { group: groupOrder }).map(r => r.name),
    ["Beta", "Zebra", "Alpha", "Ungrouped-B", "Ungrouped-A"],
  );
});

test("useTableSort cycles unsorted -> initial -> opposite -> unsorted", () => {
  const sort = useTableSort({ defaultDescending: ["updated"] });

  assert.equal(sort.key.value, null);
  assert.equal(sort.ariaSort("name"), undefined);

  // Ascending-first column.
  sort.toggle("name");
  assert.equal(sort.key.value, "name");
  assert.equal(sort.descending.value, false);
  assert.equal(sort.ariaSort("name"), "ascending");

  sort.toggle("name");
  assert.equal(sort.key.value, "name");
  assert.equal(sort.descending.value, true);
  assert.equal(sort.ariaSort("name"), "descending");

  sort.toggle("name");
  assert.equal(sort.key.value, null);
  assert.equal(sort.descending.value, false);
  assert.equal(sort.ariaSort("name"), undefined);

  // Descending-first column.
  sort.toggle("updated");
  assert.equal(sort.key.value, "updated");
  assert.equal(sort.descending.value, true);
  assert.equal(sort.ariaSort("updated"), "descending");

  sort.toggle("updated");
  assert.equal(sort.key.value, "updated");
  assert.equal(sort.descending.value, false);
  assert.equal(sort.ariaSort("updated"), "ascending");

  sort.toggle("updated");
  assert.equal(sort.key.value, null);
  assert.equal(sort.descending.value, false);

  // Switching columns resets to the new column's initial direction.
  sort.toggle("name");
  sort.toggle("updated");
  assert.equal(sort.key.value, "updated");
  assert.equal(sort.descending.value, true);

  sort.reset();
  assert.equal(sort.key.value, null);
  assert.equal(sort.descending.value, false);
});
