import { inject, markRaw, onScopeDispose, provide, shallowRef, watch, type InjectionKey } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { AcpToolCall } from "@/types";
import { chatCache } from "./byteCache";

const loadKey: InjectionKey<(tool: AcpToolCall) => Promise<AcpToolCall>> = Symbol();

export function provideChatDetails(thread: string) {
  const cache = new Map<number, { tool: AcpToolCall; bytes: number }>();
  const pending = new Map<number, Promise<AcpToolCall>>();
  let closed = false;
  function clear() {
    for (const item of cache.values()) chatCache.remove(item);
    cache.clear();
    pending.clear();
  }
  onScopeDispose(() => { closed = true; clear(); });
  provide(loadKey, async tool => {
    const index = tool.detailIndex;
    if (index == null) return tool;
    const cached = cache.get(index);
    if (cached) {
      chatCache.keep(cached, cached.bytes, () => cache.delete(index));
      return cached.tool;
    }
    const request = pending.get(index);
    if (request) return request;
    const load = invoke<ArrayBuffer>("chat_history_detail", { thread, index }).then(data => {
      const entry = JSON.parse(new TextDecoder().decode(data));
      if (entry.role !== "tool" || entry.tool.toolCallId !== tool.toolCallId) throw new Error("Tool changed");
      const item = { tool: markRaw(entry.tool), bytes: data.byteLength * 2 };
      if (!closed && pending.get(index) === load) {
        cache.set(index, item);
        chatCache.keep(item, item.bytes, () => cache.delete(index));
      }
      return item.tool;
    }).finally(() => { if (pending.get(index) === load) pending.delete(index); });
    pending.set(index, load);
    return load;
  });
  return clear;
}

export function useToolDetails(source: () => AcpToolCall[]) {
  const load = inject(loadKey)!;
  const details = shallowRef<AcpToolCall[]>([]);
  const failed = shallowRef(false);
  watch(source, (tools, _, invalidate) => {
    let stale = false;
    invalidate(() => { stale = true; });
    failed.value = false;
    if (!tools.some(tool => tool.detailIndex != null)) {
      details.value = tools;
      return;
    }
    // Keep showing a result while its saved copy loads, e.g. when a running turn turns it into a card.
    if (tools.length !== details.value.length || tools.some((tool, i) => tool.toolCallId !== details.value[i].toolCallId)) details.value = [];
    Promise.all(tools.map(load)).then(result => {
      if (!stale) details.value = result;
    }).catch(() => { if (!stale) failed.value = true; });
  }, { immediate: true });
  return { details, failed };
}
