import { ref, type Ref } from "vue";

export type SortValue = string | number | null | undefined;

const collators = new Map<string, Intl.Collator>();

function getCollator(locale = "") {
  let collator = collators.get(locale);
  if (!collator) {
    collator = new Intl.Collator(locale || undefined, { numeric: true, sensitivity: "base" });
    collators.set(locale, collator);
  }
  return collator;
}

function isMissing(value: SortValue): value is null | undefined | "" {
  return value === null || value === undefined || value === "" || (typeof value === "number" && Number.isNaN(value));
}

/** Missing/empty/NaN values always sort last in both ascending and descending order. */
export function compareSortValues(a: SortValue, b: SortValue, descending = false, locale?: string): number {
  const missingA = isMissing(a);
  const missingB = isMissing(b);
  if (missingA || missingB) return Number(missingA) - Number(missingB);
  const order = typeof a === "number" && typeof b === "number"
    ? a - b
    : getCollator(locale).compare(String(a), String(b));
  return descending ? -order : order;
}

export function sortRows<T>(
  rows: readonly T[],
  value: (row: T) => SortValue,
  descending = false,
  options?: {
    locale?: string;
    group?: (row: T) => string;
    tieBreaker?: (a: T, b: T) => number;
  },
): T[] {
  const { locale, group, tieBreaker } = options ?? {};
  return rows
    .map((row) => ({ row, group: group ? group(row) : "", value: value(row) }))
    .sort((a, b) => {
      if (group) {
        const groupOrder = a.group.localeCompare(b.group);
        if (groupOrder) return groupOrder;
      }
      return compareSortValues(a.value, b.value, descending, locale) || (tieBreaker ? tieBreaker(a.row, b.row) : 0);
    })
    .map((item) => item.row);
}

/** 3-state header sort: unsorted -> initial direction -> opposite direction -> unsorted. */
export function useTableSort<Key extends string | number>(options?: {
  defaultDescending?: readonly Key[];
}) {
  const key = ref<Key | null>(null) as Ref<Key | null>;
  const descending = ref(false);
  const initialDesc = (k: Key) => !!options?.defaultDescending?.includes(k);

  function toggle(next: Key) {
    if (key.value !== next) {
      key.value = next;
      descending.value = initialDesc(next);
    } else if (descending.value === initialDesc(next)) {
      descending.value = !descending.value;
    } else {
      key.value = null;
      descending.value = false;
    }
  }

  function ariaSort(column: Key): "ascending" | "descending" | undefined {
    if (key.value !== column) return undefined;
    return descending.value ? "descending" : "ascending";
  }

  function reset() {
    key.value = null;
    descending.value = false;
  }

  return { key, descending, toggle, ariaSort, reset };
}
