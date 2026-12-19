import { approveOperation, runOperation, type Operation, type OperationContext } from "@/lib/operations";
import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { nextTick, type Ref } from "vue";
import { flushDb } from "@/lib/db";
import { locked } from "@/lib/master";
import { newTab, paneSessions, type TermTab } from "@/lib/split";
import { passwordRequests } from "@/lib/terminalPassword";
import { t } from "@/lib/i18n";
import { useVaultEntries, type VaultRequest } from "@/lib/vault";
import { SNIPPETS_KEY, useSnippets, type Snippet } from "@/lib/snippets";
import {
  CHECKS_KEY, ENDPOINTS_KEY, MAX_ENDPOINTS, proxyBusy, proxyEndpointUrl, proxyExitStatus,
  useProxyInventory, type ProxyCheck, type ProxyEndpoint, type ExitStatus,
} from "@/lib/proxy-apps";

// Rust memeriksa skema dan izin server sebelum mengirim event ke webview utama.
type Request =
  | { name: "operation" | "operation_approve"; args: Operation }
  | VaultRequest
  | { name: "vault_list"; args: Record<string, never> }
  | { name: "ssh_connect" | "ssh_disconnect" | "ssh_sessions" | "ssh_require_closed" | "ssh_ubuntu_upgrade" | "ssh_ubuntu_upgrade_status"; args: { id: string; name: string; tab: number } }
  | { name: "snippet_list" | "snippet_add" | "snippet_edit" | "snippet_delete"; args: Partial<Snippet> }
  | { name: "proxy_list" | "proxy_add" | "proxy_edit" | "proxy_delete" | "proxy_check" | "proxy_connect" | "proxy_disconnect"; args: { url: string; new_url: string } };

function requireUnlocked() {
  if (locked.value) throw new Error("Buka kunci Vanta terlebih dahulu.");
}

async function persist(...keys: string[]) {
  await nextTick(); // tunggu watcher useDb menjadwalkan penulisan
  await Promise.all(keys.map(key => flushDb(key)));
}

function metadata({ id, name, tag, favorite }: Snippet) {
  return { id, name, tag, favorite };
}

async function snippetTool(name: string, args: Partial<Snippet>) {
  const snippets = useSnippets();
  if (name === "snippet_list") return snippets.value.map(metadata);
  const old = snippets.value.find(item => item.id === args.id);
  if (name !== "snippet_add" && !old) throw new Error("Snippet tidak ditemukan.");
  const before = snippets.value;
  const item: Snippet = {
    id: old?.id ?? crypto.randomUUID(),
    name: args.name ?? old?.name ?? "",
    tag: args.tag ?? old?.tag ?? "",
    command: args.command ?? old?.command ?? "",
    favorite: args.favorite ?? old?.favorite ?? false,
  };
  const rest = before.filter(s => s !== old);
  snippets.value = name === "snippet_delete" ? rest : [item, ...rest];
  const saved = snippets.value;
  try {
    await persist(SNIPPETS_KEY);
  } catch (error) {
    if (snippets.value === saved) snippets.value = before;
    throw error;
  }
  return name === "snippet_delete" ? { id: item.id, deleted: true } : metadata(item);
}

async function parseEndpoint(url: string) {
  if (/[\r\n]/.test(url)) throw new Error("Masukkan satu proxy.");
  const result = await invoke<{ entries: ProxyEndpoint[] }>("proxy_import", { text: url });
  requireUnlocked();
  if (result.entries.length !== 1) throw new Error("Alamat proxy tidak valid.");
  const endpoint = result.entries[0];
  return { endpoint, url: proxyEndpointUrl(endpoint) };
}

async function proxyTool(name: string, { url, new_url }: { url: string; new_url: string }) {
  if (proxyBusy.value) throw new Error("Operasi proxy masih berjalan.");
  proxyBusy.value = true;
  try {
    const { endpoints, history, recentChecks, recordCheck } = useProxyInventory();
    proxyExitStatus.value = await invoke<ExitStatus | null>("proxy_exit_status");
    requireUnlocked();
    const active = proxyExitStatus.value ? proxyEndpointUrl(proxyExitStatus.value.endpoint) : null;
    if (name === "proxy_list") {
      return { active, proxies: endpoints.value.map(row => ({ url: row.url, lastCheck: recentChecks(row.url)[0] ?? null })) };
    }
    if (name === "proxy_disconnect") {
      if (active !== url) throw new Error("URL bukan Proxy Exit aktif.");
      await invoke("proxy_exit_disconnect");
      proxyExitStatus.value = null;
      return { url, active: false };
    }
    const row = endpoints.value.find(item => item.url === url);
    if (name !== "proxy_add" && !row) throw new Error("Proxy tidak ditemukan.");
    if (row && name === "proxy_check") {
      const check = await invoke<ProxyCheck>("proxy_check", { endpoint: row.endpoint });
      requireUnlocked();
      recordCheck(url, check);
      await persist(CHECKS_KEY);
      return check;
    }
    if (row && name === "proxy_connect") {
      const progress = new Channel<ProxyCheck>(check => { if (!locked.value) recordCheck(url, check); });
      proxyExitStatus.value = await invoke<ExitStatus>("proxy_exit_connect", { endpoint: row.endpoint, progress });
      return { url, active: true, exitIp: proxyExitStatus.value.exitIp };
    }
    if (url === active) throw new Error("Putuskan Proxy Exit terlebih dahulu.");
    const before = endpoints.value;
    const replacement = name === "proxy_delete" ? null : await parseEndpoint(name === "proxy_edit" ? new_url : url);
    if (replacement && before.some(item => item.url === replacement.url)) throw new Error("Proxy sudah ada.");
    if (!row && before.length >= MAX_ENDPOINTS) throw new Error("Daftar proxy penuh.");
    endpoints.value = row
      ? before.flatMap(item => item !== row ? [item] : replacement ? [replacement] : [])
      : [...before, replacement!];
    const saved = endpoints.value;
    try {
      await persist(ENDPOINTS_KEY);
    } catch (error) {
      if (endpoints.value === saved) endpoints.value = before;
      throw error;
    }
    if (row) {
      delete history.value[url];
      await persist(CHECKS_KEY);
    }
    return replacement ? { url: replacement.url } : { url, deleted: true };
  } finally {
    proxyBusy.value = false;
  }
}

export function listenWorkspaceTools(terms: Ref<TermTab[]>, closeTerm: (key: number) => void, context: OperationContext, openVault: (request: VaultRequest) => Promise<void>) {
  async function execute(request: Request) {
    const { name, args } = request;
    requireUnlocked();
    switch (name) {
      case "operation_approve": return approveOperation(args);
      case "operation": return runOperation(args, terms.value, closeTerm, context);
      case "ssh_sessions":
        return terms.value.filter(tab => tab.id && !tab.transfer).map(tab => ({ id: tab.id, tab: tab.key, name: tab.name }));
      case "ssh_require_closed":
        if (terms.value.some(tab => tab.id === args.id)) throw new Error("Tutup tab dan transfer SSH ini terlebih dahulu.");
        return true;
      case "ssh_connect": {
        const tab = newTab(args.id, args.name);
        tab.background = true;
        terms.value.push(tab);
        return { id: args.id, tab: tab.key, state: "opening" };
      }
      case "ssh_ubuntu_upgrade": {
        const existing = terms.value.find(tab => tab.id === args.id &&
          (tab.ubuntuUpgrade?.state === "opening" || tab.ubuntuUpgrade?.state === "running"));
        if (existing) return { id: existing.id, tab: existing.key, ...existing.ubuntuUpgrade };
        const tab = newTab(args.id, `${args.name} · ${t("Pembaruan Ubuntu", "Ubuntu update")}`);
        tab.ubuntuUpgrade = { state: "opening" };
        terms.value.push(tab);
        return { id: tab.id, tab: tab.key, ...tab.ubuntuUpgrade };
      }
      case "ssh_ubuntu_upgrade_status": {
        const tab = terms.value.find(tab => tab.key === args.tab && tab.id === args.id);
        if (!tab?.ubuntuUpgrade) throw new Error("Tab pembaruan Ubuntu tidak ditemukan.");
        const waiting_for_password = passwordRequests.some(request => request.session === paneSessions.get(tab.pane));
        return { id: tab.id, tab: tab.key, ...tab.ubuntuUpgrade, waiting_for_password };
      }
      case "ssh_disconnect": {
        const tab = terms.value.find(item => item.key === args.tab && item.id && item.id === args.id && !item.transfer);
        if (!tab) throw new Error("Tab SSH tidak ditemukan.");
        closeTerm(tab.key);
        return { id: args.id, tab: tab.key, closed: true };
      }
      case "vault_list":
        return useVaultEntries().value.map(({ id, name, kind }) => ({ id, name, kind }));
      case "vault_add":
      case "vault_delete":
        await openVault(request);
        return { status: "pending_user_action", message: "Dialog dibuka. Menunggu tindakan pengguna di Vanta." };
      case "snippet_list":
      case "snippet_add":
      case "snippet_edit":
      case "snippet_delete":
        return snippetTool(name, args);
      case "proxy_list":
      case "proxy_add":
      case "proxy_edit":
      case "proxy_delete":
      case "proxy_check":
      case "proxy_connect":
      case "proxy_disconnect":
        return proxyTool(name, args);
      default:
        throw new Error("Tool tidak dikenal.");
    }
  }

  return listen<Request & { id: number }>("workspace-tool", async ({ payload }) => {
    let ok = false;
    let result: unknown;
    try {
      result = await execute(payload);
      requireUnlocked();
      ok = true;
    } catch (error) {
      result = error instanceof Error ? error.message : "Operasi gagal. Periksa Log di Vanta.";
    }
    await invoke("browser_tool_result", { id: payload.id, ok, result });
  });
}
