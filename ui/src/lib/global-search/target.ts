import { nextTick, onMounted, ref, watch } from "vue";
import { locked } from "@/lib/master";
import type { SearchTarget } from "./types";

// An async destination can mount after navigation. Consume the request only when its list exists.
export function useSearchTarget(
  props: { target?: SearchTarget }, handled: () => void,
  select: (target: SearchTarget) => number | undefined,
) {
  const list = ref<{ reveal: (index: number) => void }>();
  const highlighted = ref("");
  async function apply(target?: SearchTarget) {
    if (!target || locked.value) return;
    const index = select(target);
    handled();
    if (index == null || index < 0) return;
    highlighted.value = target.id;
    await nextTick();
    list.value?.reveal(index);
    await nextTick();
    if (locked.value) return;
    const row = document.querySelector<HTMLElement>("[data-search-destination]");
    row?.scrollIntoView({ block: "nearest" });
    if (target.operation === "open") row?.focus({ preventScroll: true });
  }
  onMounted(() => apply(props.target));
  watch(() => props.target, apply, { flush: "post" });
  return { list, highlighted };
}
