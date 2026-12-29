import { getCurrentScope, onScopeDispose, ref, watch } from "vue";

export const DEFAULT_TABLE_SEARCH_DEBOUNCE_MS = 120;

export function useTableSearch(delay = DEFAULT_TABLE_SEARCH_DEBOUNCE_MS) {
  const query = ref("");
  const term = ref("");
  let timer: ReturnType<typeof setTimeout> | undefined;

  function clearTimer() {
    if (timer !== undefined) {
      clearTimeout(timer);
      timer = undefined;
    }
  }

  watch(query, (value) => {
    const next = value.trim().toLowerCase();
    clearTimer();
    if (!next || delay <= 0) {
      term.value = next;
      return;
    }
    if (next === term.value) return;
    timer = setTimeout(() => {
      timer = undefined;
      term.value = next;
    }, delay);
  }, { flush: "sync" });

  if (getCurrentScope()) onScopeDispose(clearTimer);

  function matches(...fields: (string | null | undefined)[]) {
    const needle = term.value;
    return !needle || fields.some(field => field?.toLowerCase().includes(needle));
  }

  return { query, term, matches };
}
