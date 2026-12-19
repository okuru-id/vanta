export type DockerSection = "list" | "images" | "volumes" | "networks" | "stats";
type Row = { name: string; cells: string[]; created?: string; port?: string };
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

function bytes(value: string) {
  const match = /^(\d+(?:\.\d+)?)\s*([kmgtpe]?)(i?)b/i.exec(value);
  if (!match) return NaN;
  return Number(match[1]) * (match[3] ? 1024 : 1000) ** (" kmgtpe".indexOf(match[2].toLowerCase()));
}

function key(row: Row, section: DockerSection, column: number) {
  if (column === 0) return row.name;
  const value = row.cells[column - 1] || "";
  if (section === "list" && column === 3) return row.port;
  if (section === "images" && column === 2) return bytes(value);
  if ((section === "images" || section === "networks") && column === 3) {
    // Docker prints local time, numeric UTC offset and a timezone abbreviation.
    const iso = (row.created || value).replace(
      /^(\d{4}-\d\d-\d\d) (\d\d:\d\d:\d\d)(?:\.\d+)? ([+-]\d\d)(\d\d).*$/, "$1T$2$3:$4",
    );
    return Date.parse(iso);
  }
  if (section === "stats") {
    if (column === 1 || column === 5) return parseFloat(value);
    if (column === 2) return bytes(value);
    return value.split("/").reduce((total, part) => total + bytes(part.trim()), 0);
  }
  return value;
}

export function sortDockerRows<T extends Row>(rows: T[], section: DockerSection, column: number, descending: boolean): T[] {
  if (column < 0) return rows;
  return rows.map(row => ({ row, value: key(row, section, column) }))
    .sort(({ value: a }, { value: b }) => {
      const missingA = !a && a !== 0;
      const missingB = !b && b !== 0;
      if (missingA || missingB) return Number(missingA) - Number(missingB);
      const order = typeof a === "number" && typeof b === "number" ? a - b : collator.compare(String(a), String(b));
      return descending ? -order : order;
    })
    .map(item => item.row);
}
