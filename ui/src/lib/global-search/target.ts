import { nextTick, onMounted, onScopeDispose, ref, watch } from "vue";
import { toast } from "vue-sonner";
import { t } from "@/lib/i18n";
import { locked } from "@/lib/master";
import type { SearchTarget } from "./types";

// An async destination can mount after navigation. Consume the request only when its list exists.
export function useSearchTarget(
  props: { target?: SearchTarget }, handled: () => void,
  select: (target: SearchTarget) => number | undefined | Promise<number | undefined>,
  options?: { root: () => HTMLElement | null; ready?: () => boolean; reveal?: (index: number) => void },
) {
  const list = ref<{ reveal: (index: number) => void }>();
  const highlighted = ref("");
  let request = 0;
  onScopeDispose(() => { request++; });
  async function apply(target?: SearchTarget) {
    if (!target || locked.value || options?.ready?.() === false) return;
    const revision = ++request;
    const selection = select(target);
    const index = selection instanceof Promise ? await selection : selection;
    if (request !== revision || props.target !== target || locked.value) return;
    handled();
    if (index == null) return;
    if (index < 0) {
      highlighted.value = "";
      toast.info(t("Item sudah tidak tersedia.", "This item is no longer available."));
      return;
    }
    highlighted.value = target.id;
    await nextTick();
    if (request !== revision || locked.value) return;
    if (options?.reveal) options.reveal(index);
    else list.value?.reveal(index);
    await nextTick();
    if (request !== revision || locked.value) return;
    const root = options ? options.root() : document;
    const row = root?.querySelector<HTMLElement>("[data-search-destination]");
    row?.scrollIntoView({ block: "nearest" });
    if (target.operation === "open") row?.focus({ preventScroll: true });
  }
  onMounted(() => apply(props.target));
  watch([() => props.target, () => options?.ready?.()], ([target]) => apply(target), { flush: "post" });
  return { list, highlighted };
}
