import { computed, reactive, ref, watch } from "vue";
import { t } from "@/lib/i18n";

type Option = { value: string; label: string; flag?: string };

export function useFilter(label: () => string, choices: () => Option[]) {
  const options = computed(choices);
  const selected = ref<string[]>([]);
  watch(options, items => {
    const valid = selected.value.filter(value => items.some(item => item.value === value));
    if (valid.length !== selected.value.length) selected.value = valid;
  });
  function matches(value?: string | null) {
    return !selected.value.length || selected.value.includes(value ?? "");
  }
  function reset() {
    selected.value = [];
  }
  return reactive({ label: computed(label), options, selected, matches, reset });
}

export type TableFilter = ReturnType<typeof useFilter>;

export function useGroupFilter(names: () => string[]) {
  return useFilter(() => t("Grup", "Group"), () => {
    const groups = names();
    return groups.length ? [
      ...groups.map(value => ({ value, label: value })),
      { value: "", label: t("Tanpa grup", "No group") },
    ] : [];
  });
}

export function useFavoriteFilter() {
  return useFilter(() => "", () => [{ value: "favorite", label: t("Favorit", "Favorites") }]);
}
