import { computed, ref, watch, type Ref } from "vue";
import { invoke } from "@/lib/activityIpc";
import { useDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { locked } from "@/lib/master";
import { providers, fileResult } from "./providers";
import { useRegistry } from "./registry";
import { createIndexer, groupResults, inScope, keyOf, parseQuery, prefixes, rank } from "./ranking";
import { remember } from "./history";
import type { FileItem, FileSearchBatch, FileSearchFolder, HistoryEntry, Resources, Scope, SearchResult } from "./types";

export const fileRevision = ref(0);
export function useGlobalSearch(data: Resources, open: Ref<boolean>, folder: Ref<FileSearchFolder | undefined>) {
  const query = ref("");
  const tab = ref<Scope>("all");
  const connecting = ref(false);
  const parsed = computed(() => parseQuery(query.value, tab.value));
  const enabled = computed(() => open.value && !locked.value);
  const history = useDb<HistoryEntry[]>("vanta-search-history", []);
  const expanded = ref<Record<string, number>>({});
  const recursiveQuery = ref("");
  const recursiveLimited = ref(false);
  const wantsLogs = computed(() => !!parsed.value.text && inScope(parsed.value.scope, "logs"));
  const scopedFolder = computed(() => parsed.value.scope === "files" ? folder.value : undefined);
  const folderChanged = computed(() => {
    const current = scopedFolder.value;
    return !!current && data.files[current.side]?.token !== current.token;
  });
  const wantsFiles = computed(() => !scopedFolder.value &&
    (parsed.value.scope === "files" || (!!parsed.value.text && parsed.value.scope === "all")));
  const roots = computed(() => [data.currentThread?.cwd, data.files.local?.path]);
  const truncated = ref([false, false]);
  const sources = providers(data, () => wantsLogs.value);
  sources.push({ kind: "files", search() {
    const current = scopedFolder.value;
    if (folderChanged.value || (!current && !wantsFiles.value)) return [];
    const items = data.files.items;
    return (current ? items.filter(item => item.server === current.server) : items).map(fileResult);
  } });
  // Keep a single snapshot per live root. Switching filters or reopening does not rescan.
  for (const slot of [0, 1]) {
    let cache: Promise<SearchResult[]> | undefined;
    const root = computed(() => {
      const path = roots.value[slot];
      if (!path || path === "~" || (slot === 1 && path === roots.value[0])) return;
      return path;
    });
    watch([root, fileRevision, locked], () => {
      cache = undefined;
      truncated.value[slot] = false;
    }, { flush: "sync" });
    sources.push({ kind: "files", search() {
      void fileRevision.value;
      if (!wantsFiles.value || !root.value) return [];
      if (cache) return cache;
      const request: Promise<SearchResult[]> = invoke<{ items: FileItem[]; truncated: boolean }>("global_file_index", { root: root.value })
        .then(result => {
          if (cache !== request) return [];
          truncated.value[slot] = result.truncated;
          return result.items.map(fileResult);
        }).catch(error => {
          if (cache === request) cache = undefined;
          throw error;
        });
      cache = request;
      return cache;
    } });
  }
  const recursiveFolder = computed(() => {
    if (parsed.value.scope !== "files" || folderChanged.value) return;
    return scopedFolder.value ?? data.files.remote;
  });
  const canRecurse = computed(() => !!recursiveFolder.value && !!parsed.value.text);
  sources.push({ kind: "files", search(signal) {
    recursiveLimited.value = false;
    const current = recursiveFolder.value;
    const term = recursiveQuery.value;
    if (!term || !current) return [];
    const { path, server, hidden } = current;
    return new Promise<SearchResult[]>((resolve, reject) => {
      const timer = setTimeout(() => {
        invoke<FileItem[]>("search_files", { path, server: server ?? null, query: term }).then(rows => {
          if (signal.aborted) return;
          recursiveLimited.value = rows.length >= 300;
          const visible = hidden ? rows : rows.filter(item => !item.name.startsWith("."));
          resolve(visible.map(item => fileResult({ ...item, server })));
        }, reject);
      }, 200);
      signal.addEventListener("abort", () => { clearTimeout(timer); resolve([]); }, { once: true });
    });
  } });
  const { index, errors, pending } = useRegistry(sources, enabled, createIndexer());
  watch([open, () => parsed.value.scope], () => {
    if (!open.value || parsed.value.scope !== "vpn") connecting.value = false;
  });
  watch([query, tab, open, recursiveFolder], () => {
    expanded.value = {};
    recursiveQuery.value = "";
  }, { flush: "sync" });
  watch(locked, () => { query.value = ""; tab.value = "all"; });
  const byId = computed(() => new Map(index.value.map(row => [row.key, row.item])));
  watch(enabled, value => {
    if (!value) return;
    const valid = history.value.filter(h => byId.value.has(h.key));
    if (valid.length !== history.value.length) history.value = valid;
  }, { flush: "post" });
  const groups = computed(() => {
    const { text, scope } = parsed.value;
    const groups = new Map<string, SearchResult[]>();
    if (!enabled.value) return groups;
    if (scope === "help") {
      groups.set("help", Object.entries(prefixes).filter(([p]) => p !== "?").map(([p, target]) => ({
        kind: "actions", id: "prefix-" + p, primary: "filter", title: p + "   " + labels.value[target], scope: target,
      })));
    } else if (!text && scope === "all") {
      const used = new Set<string>();
      function add(group: string, items: (SearchResult | undefined)[], max: number) {
        const rows: SearchResult[] = [];
        for (const item of items) {
          if (!item || used.has(keyOf(item))) continue;
          used.add(keyOf(item));
          rows.push(item);
          if (rows.length === max) break;
        }
        if (rows.length) groups.set(group, rows);
      }
      const saved = history.value.filter(h => byId.value.has(h.key));
      const known = (h: HistoryEntry) => byId.value.get(h.key)!;
      const last = index.value.filter(i => i.item.last).sort((a,b) => b.item.last! - a.item.last!).map(i => i.item);
      const frequent = saved.filter(h => h.count > 1).sort((a,b) => b.count - a.count).slice(0, 3);
      const favorites = new Set(frequent.map(h => h.key));
      add("recent", [...saved.map(known), ...last].filter(r => !favorites.has(keyOf(r))), 5);
      add("searched", saved.filter(h => h.searched).map(h => ({
        kind: "actions", id: "history-" + h.key, title: known(h).title, subtitle: t("Cari lagi", "Search again") + " · " + labels.value[h.scope], primary: "filter", scope: h.scope,
      })), 3);
      add("frequent", frequent.map(known), 3);
      add("quick", ["actions:new-terminal", "actions:new-thread", "actions:connect-vpn", "pages:preferences"].map(key => byId.value.get(key)), 4);
    } else {
      const rows = rank(index.value, text, scope, data.context, history.value);
      if (scope === "vpn" && connecting.value) {
        const available = rows.filter(r => r.actions?.includes("connect"));
        return groupResults(available.map(row => ({ ...row, primary: "connect" })), false);
      }
      return groupResults(rows, !!text && scope === "all");
    }
    return groups;
  });
  const results = computed(() => {
    const list: { key: string; row: SearchResult; heading?: string }[] = [];
    for (const [group, items] of groups.value) {
      const limit = expanded.value[group] || 5;
      items.slice(0, limit).forEach((row, i) => list.push({ key: keyOf(row), row, heading: i ? undefined : labels.value[group] }));
      if (items.length > limit) list.push({
        key: "more:" + group,
        row: { id: group, kind: "actions", primary: "more", title: t("Tampilkan lagi", "Show more") + " · " + (items.length - limit) },
      });
    }
    return list;
  });
  const labels = computed<Record<string,string>>(() => ({
    all: t("Semua", "All"), ssh: t("Host", "Hosts"), vpn: "VPN", agent: t("Agent", "Agents"),
    files: t("File", "Files"), actions: t("Aksi", "Actions"), threads: t("Sesi agent", "Agent sessions"),
    local: "Terminal", snippets: "Snippets", vault: "Vault", keys: t("Kunci SSH", "SSH keys"),
    pages: t("Halaman", "Pages"), preferences: t("Pengaturan", "Preferences"), proxy: "Proxy",
    logs: "Log", orchestrators: t("Orkestrator", "Orchestrators"), help: t("Bantuan pencarian", "Search help"),
    best: t("Paling sesuai", "Best match"), recent: t("Terbaru", "Recent"), frequent: t("Sering diakses", "Frequently used"),
    searched: t("Pencarian terakhir", "Recent searches"), quick: t("Aksi cepat", "Quick actions"),
  }));
  function record(item: SearchResult) {
    history.value = remember(history.value, keyOf(item), parsed.value.scope, !!parsed.value.text);
  }
  const batch = computed<FileSearchBatch | undefined>(() => {
    const current = scopedFolder.value;
    if (!current || folderChanged.value || !parsed.value.text || pending.value.includes("files")) return;
    const items = groups.value.get("files")?.flatMap(row => row.file ? [row.file] : []);
    if (items?.length) return { folder: current, items, limited: recursiveLimited.value };
  });
  return {
    query, tab, connecting, parsed, expanded, labels, results, errors, pending, groups, record,
    scopedFolder, folderChanged, batch, canRecurse, recursiveFolder, recursiveQuery,
    truncated: computed(() => recursiveLimited.value || (wantsFiles.value && truncated.value.some(Boolean))),
  };
}
