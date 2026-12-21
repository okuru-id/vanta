import { onScopeDispose, watch, type Ref } from "vue";

const IDLE_MS = 60_000;

interface BrowserTab {
  opened: boolean;
  loading: boolean;
  devtoolsOpen: boolean;
  tools: number;
}

/** Only arm timers for idle native pages. Switching unrelated tabs must not restart them. */
export function useIdleBrowserTabs<T extends BrowserTab>(
  tabs: Ref<T[]>,
  keep: (tab: T) => boolean,
  idleUrl: (tab: T) => Promise<unknown>,
  release: (tab: T, url: string) => void,
) {
  const timers = new Map<T, ReturnType<typeof setTimeout>>();
  const idle = (tab: T) => tab.opened && !tab.loading && !tab.devtoolsOpen && !tab.tools && !keep(tab);

  function schedule(tab: T) {
    const timer = setTimeout(async () => {
      const url = await idleUrl(tab).catch(() => null);
      // The tab may have been used, closed, or even hidden again during native IPC.
      if (timers.get(tab) !== timer) return;
      timers.delete(tab);
      if (!idle(tab) || !tabs.value.includes(tab)) return;
      if (typeof url === "string" && /^https?:\/\//i.test(url)) release(tab, url);
      else schedule(tab);
    }, IDLE_MS);
    timers.set(tab, timer);
  }

  watch(() => new Set(tabs.value.filter(idle)), (candidates) => {
    for (const [tab, timer] of timers) {
      if (candidates.has(tab)) continue;
      clearTimeout(timer);
      timers.delete(tab);
    }
    for (const tab of candidates) if (!timers.has(tab)) schedule(tab);
  }, { immediate: true });

  onScopeDispose(() => {
    for (const timer of timers.values()) clearTimeout(timer);
    timers.clear();
  });
}
