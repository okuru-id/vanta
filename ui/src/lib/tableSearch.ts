import { computed, ref } from "vue";

export function useTableSearch() {
  const query = ref("");
  const term = computed(() => query.value.trim().toLowerCase());
  function matches(...fields: (string | null | undefined)[]) {
    return !term.value || fields.some(field => field?.toLowerCase().includes(term.value));
  }
  return { query, matches };
}
