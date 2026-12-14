import { computed, ref, shallowRef, watchEffect, type Ref } from "vue";
import type { SearchProvider, SearchResult } from "./types";

// Reactive inputs invalidate only their own provider. Abandoned requests cannot publish.
export function useRegistry<Entry>(
  providers: SearchProvider[], enabled: Ref<boolean>, project: (item: SearchResult) => Entry | undefined,
) {
  const sources = providers.map(provider => {
    const retry = ref(0);
    const error = ref(false), pending = ref(false);
    const index = shallowRef<Entry[]>([]);
    watchEffect(cleanup => {
      void retry.value;
      error.value = pending.value = false;
      index.value = [];
      if (!enabled.value) return;

      const controller = new AbortController();
      cleanup(() => controller.abort());
      const signal = controller.signal;
      const fail = () => {
        if (signal.aborted) return;
        error.value = true;
        pending.value = false;
      };
      async function publish(items: SearchResult[]) {
        if (signal.aborted) return;
        const entries: Entry[] = [];
        let start = performance.now();
        for (let i = 0; i < items.length; i++) {
          const entry = project(items[i]);
          if (entry !== undefined) entries.push(entry);
          // Yield during large initial filesystem snapshots so typing stays responsive.
          if (i % 256 === 255 && performance.now() - start > 8) {
            pending.value = true;
            await new Promise(resolve => setTimeout(resolve, 0));
            if (signal.aborted) return;
            start = performance.now();
          }
        }
        pending.value = false;
        index.value = entries;
      }
      try {
        const result = provider.search(signal);
        if (Array.isArray(result)) void publish(result).catch(fail);
        else {
          pending.value = true;
          void result.then(publish).catch(fail);
        }
      } catch { fail(); }
    });
    return { kind: provider.kind, retry: () => retry.value++, error, pending, index };
  });
  return {
    index: computed(() => sources.flatMap(s => s.index.value)),
    errors: computed(() => sources.filter(s => s.error.value)),
    pending: computed(() => sources.filter(s => s.pending.value).map(s => s.kind)),
  };
}
