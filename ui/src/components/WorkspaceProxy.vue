<script setup lang="ts">
import { computed, onActivated, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Activity, ArrowRight, ClipboardCopy, Plug, Plus, RefreshCw, Search, Trash2, Unplug } from "@lucide/vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Textarea } from "@/components/ui/textarea";
import { useDb } from "@/lib/db";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { t } from "@/lib/i18n";

type Scheme = "http" | "https" | "socks5";
interface ProxyEndpoint { protocol: Scheme; host: string; port: number }
interface ProxyRow { url: string; endpoint: ProxyEndpoint }
interface ExitStatus { endpoint: ProxyEndpoint; exitIp: string; checkedAt: number }
interface ProxyCheck { alive: boolean; latencyMs: number; checkedAt: number; exitIp?: string; reason?: string }
const tab = ref("finder");
const query = ref("");
const protocol = ref("all");
const resultFilter = ref("all");
const latencySort = ref("import");
const address = ref("");
const endpoints = useDb<ProxyRow[]>("vanta-proxy-endpoints", []);
const selected = ref("");
const error = ref("");
const notice = ref("");
const exitStatus = ref<ExitStatus | null>(null);
const busy = ref(false);
const history = useDb<Record<string, ProxyCheck[]>>("vanta-proxy-check-history", {});
const WEEK_MS = 7 * 24 * 60 * 60 * 1000;
function recentChecks(url: string) {
  return (history.value[url] ?? []).filter(item => item.checkedAt >= Date.now() - WEEK_MS);
}
function lastCheck(url: string) { return recentChecks(url)[0]; }
function endpointUrl(endpoint: ProxyEndpoint) {
  const { protocol, host, port } = endpoint;
  return `${protocol}://${host.includes(":") && !host.startsWith("[") ? `[${host}]` : host}:${port}`;
}
const active = computed(() => exitStatus.value ? endpointUrl(exitStatus.value.endpoint) : "");
const filtered = computed(() => {
  const term = query.value.trim().toLowerCase();
  const rows = endpoints.value.filter(row => {
    const check = lastCheck(row.url);
    return (protocol.value === "all" || row.endpoint.protocol === protocol.value) && row.url.toLowerCase().includes(term)
      && (resultFilter.value === "all" || (resultFilter.value === "untested" ? !check : check?.alive === (resultFilter.value === "reachable")));
  });
  if (latencySort.value === "asc") rows.sort((a, b) => {
    const first = lastCheck(a.url), second = lastCheck(b.url);
    return (first?.alive ? first.latencyMs : Number.MAX_SAFE_INTEGER)
      - (second?.alive ? second.latencyMs : Number.MAX_SAFE_INTEGER);
  });
  return rows;
});
function showError(err: unknown, fallback: string) {
  const detail = err instanceof Error ? err.message : typeof err === "string" ? err : "";
  error.value = detail ? `${fallback} ${detail}` : fallback;
}
async function perform(operation: () => Promise<void>, fallback: string) {
  if (busy.value) return;
  busy.value = true;
  error.value = "";
  notice.value = "";
  try { await operation(); }
  catch (err) { showError(err, fallback); }
  finally { busy.value = false; }
}
interface ImportResult { entries: ProxyEndpoint[]; rejected: number; duplicates: number }
function mergeInventory(data: ImportResult) {
  const seen = new Set(endpoints.value.map(row => row.url));
  let duplicate = data.duplicates;
  let full = 0;
  const rows: ProxyRow[] = [];
  for (const endpoint of data.entries) {
    const url = endpointUrl(endpoint);
    if (seen.has(url)) { duplicate++; continue; }
    if (endpoints.value.length + rows.length >= 200) { full++; continue; }
    seen.add(url);
    rows.push({ url, endpoint });
  }
  endpoints.value.push(...rows);
  const added = rows.length;
  notice.value = t(`${added} ditambah · ${duplicate} duplikat · ${data.rejected} ditolak`, `${added} added · ${duplicate} duplicates · ${data.rejected} rejected`);
  if (full) error.value = t("Daftar penuh (maks. 200 endpoint).", "The list is full (max 200 endpoints).");
  else if (!added && !duplicate) error.value = t("Tidak ada alamat proxy yang valid.", "No valid proxy addresses.");
  return added || duplicate;
}
async function add() {
  const raw = address.value.trim();
  if (!raw) return;
  await perform(async () => {
    if (mergeInventory(await invoke<ImportResult>("proxy_import", { text: raw }))) address.value = "";
  }, t("Impor gagal.", "Import failed."));
}
async function fetchSource() {
  await perform(async () => {
    try {
      mergeInventory(await invoke<ImportResult>("proxy_fetch_source"));
    } catch (err) {
      if (err === "proxy_source_rate_limited") {
        error.value = t("ProxyLister membatasi permintaan. Coba lagi nanti atau impor secara manual.", "ProxyLister is rate limiting requests. Try again later or import manually.");
      } else if (err === "proxy_source_cooldown") {
        error.value = t("Jeda pengambilan masih aktif. Coba lagi nanti.", "The refresh cooldown is still active. Try again later.");
      } else {
        error.value = t("Daftar ProxyLister tidak dapat dimuat. Anda tetap dapat mengimpor alamat secara manual.", "Could not load ProxyLister. You can still import addresses manually.");
      }
    }
  }, t("Daftar tidak dapat dimuat.", "Could not load the list."));
}
function choose(row: ProxyRow) {
  selected.value = row.url;
  tab.value = "exit";
  error.value = "";
}
function remove(row: ProxyRow) {
  endpoints.value = endpoints.value.filter(item => item.url !== row.url);
  if (selected.value === row.url) selected.value = "";
  delete history.value[row.url];
}
function copyValue(row: ProxyRow, format: string) {
  const url = row.endpoint.protocol === "socks5" ? row.url.replace(/^socks5:/, "socks5h:") : row.url;
  if (format === "curl") return `curl --proxy '${url}' https://example.com/`;
  if (format === "python") return `# For SOCKS: pip install 'requests[socks]'\nimport requests\nresponse = requests.get("https://example.com/", proxies={"https": ${JSON.stringify(url)}}, timeout=10)`;
  if (format === "browser") return `${t("Atur proxy manual di pengaturan browser; dukungan protokol berbeda per browser.", "Set a manual proxy in browser settings; protocol support differs by browser.")}\n${row.endpoint.protocol.toUpperCase()} · ${row.endpoint.host} · ${row.endpoint.port}`;
  return row.url;
}
const copyFormat = ref("address");
async function copy(row: ProxyRow) {
  error.value = "";
  try {
    await navigator.clipboard.writeText(copyValue(row, copyFormat.value));
    notice.value = t("Alamat disalin.", "Address copied.");
  } catch {
    error.value = t("Clipboard tidak tersedia. Salin alamat langsung dari daftar.", "Clipboard is unavailable. Copy the address directly from the list.");
  }
}
async function testProxy(row: ProxyRow) {
  await perform(async () => {
    const result = await invoke<ProxyCheck>("proxy_check", { endpoint: row.endpoint });
    const checkedAt = result.checkedAt < 1e12 ? result.checkedAt * 1000 : result.checkedAt;
    history.value[row.url] = [{ ...result, checkedAt }, ...recentChecks(row.url)].slice(0, 10);
    notice.value = t("Pengujian selesai.", "Test finished.");
  }, t("Pengujian gagal.", "Test failed."));
}
async function connect() {
  const row = endpoints.value.find(item => item.url === selected.value);
  if (!row) return;
  await perform(async () => {
    exitStatus.value = await invoke<ExitStatus>("proxy_exit_connect", { endpoint: row.endpoint });
    notice.value = t("Proxy Exit aktif.", "Proxy Exit is active.");
  }, t("Gagal mengaktifkan Proxy Exit.", "Could not activate Proxy Exit."));
}
async function disconnect() {
  await perform(async () => {
    await invoke("proxy_exit_disconnect");
    exitStatus.value = null;
    notice.value = t("Proxy Exit diputuskan.", "Proxy Exit disconnected.");
  }, t("Gagal memutuskan Proxy Exit.", "Could not disconnect Proxy Exit."));
}
function timeLabel(checkedAt: number) {
  return new Date(checkedAt < 1e12 ? checkedAt * 1000 : checkedAt).toLocaleString();
}
function reasonLabel(reason?: string) {
  if (reason === "timeout") return t("Waktu tunggu habis", "Timed out");
  if (reason === "unreachable") return t("Tidak dapat dijangkau", "Unreachable");
  if (reason === "unexpected_response") return t("Respons cek IP tidak valid", "Unexpected IP-check response");
  return "";
}
function resultLabel(url: string) {
  const result = lastCheck(url);
  if (!result) return t("Belum diuji", "Not tested");
  const stamp = timeLabel(result.checkedAt);
  const reason = reasonLabel(result.reason);
  return result.alive
    ? `${t("Lolos tes terakhir", "Last check passed")} · ${result.latencyMs} ms · ${stamp}${result.exitIp ? ` · ${result.exitIp}` : ""}`
    : `${t("Gagal", "Failed")}${reason ? ` · ${reason}` : ""} · ${stamp}`;
}
onActivated(() => void perform(async () => {
  for (const url of Object.keys(history.value)) {
    const recent = recentChecks(url);
    if (!recent.length) delete history.value[url];
    else if (recent.length < history.value[url].length) history.value[url] = recent;
  }
  exitStatus.value = await invoke<ExitStatus | null>("proxy_exit_status");
  if (!selected.value) selected.value = active.value;
}, t("Status Proxy Exit tidak dapat diperiksa.", "Could not check Proxy Exit status.")));
</script>

<template>
  <Tabs v-model="tab" class="grid gap-3" :aria-busy="busy">
    <TabsList class="w-fit">
      <TabsTrigger value="finder"><Search class="size-4" /> ProxyFinder</TabsTrigger>
      <TabsTrigger value="exit"><Plug class="size-4" /> Proxy Exit</TabsTrigger>
    </TabsList>

    <p v-if="error" role="alert" class="rounded-md border border-destructive/30 bg-destructive/5 px-3 py-2 text-xs text-destructive">{{ error }}</p>
    <p role="status" aria-live="polite" :class="notice ? 'text-xs text-muted-foreground' : 'sr-only'">{{ notice }}</p>

    <TabsContent value="finder" class="mt-0 min-w-0">
      <Card class="gap-4 py-4">
        <CardHeader class="px-4">
          <CardTitle class="text-sm">{{ t("Daftar proxy", "Proxy inventory") }}</CardTitle>
          <CardDescription>{{ t("Impor proxy yang Anda diizinkan gunakan, satu IP publik dan port per baris, tanpa kredensial. Uji mengirim permintaan cek IP melalui proxy yang dipilih.", "Import proxies you are authorized to use, one public IP and port per line, without credentials. Test sends an IP check through the chosen proxy.") }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-3 px-4">
          <div class="flex flex-wrap items-center justify-between gap-2 rounded-lg border bg-muted/30 px-3 py-2">
            <div>
              <p class="text-xs font-medium">ProxyLister</p>
              <p class="text-xs text-muted-foreground">{{ t("Sumber publik pihak ketiga. Hasil belum diuji dan tidak diaktifkan otomatis.", "Third-party public source. Results are untested and are never activated automatically.") }}</p>
            </div>
            <Button variant="outline" size="sm" :disabled="busy" @click="fetchSource"><RefreshCw class="size-4" /> {{ t("Ambil dari ProxyLister", "Fetch from ProxyLister") }}</Button>
          </div>
          <form class="grid grid-cols-[minmax(0,1fr)_auto] gap-2" @submit.prevent="add">
            <Textarea v-model="address" rows="2" maxlength="16000" class="min-h-16 resize-y font-mono text-xs" placeholder="http://IP-publik:8080" :aria-label="t('Alamat proxy, satu per baris', 'Proxy addresses, one per line')" />
            <Button type="submit" size="sm" class="h-9" :disabled="busy || !address.trim()"><Plus class="size-4" /> {{ t("Impor", "Import") }}</Button>
          </form>
          <div v-if="endpoints.length" class="flex flex-wrap items-center gap-2">
            <div class="relative min-w-40 flex-1">
              <Search class="pointer-events-none absolute top-2.5 left-2.5 size-4 text-muted-foreground" />
              <Input v-model="query" class="h-9 pl-8" :placeholder="t('Cari IP atau port', 'Find IP or port')" :aria-label="t('Cari proxy', 'Find proxy')" />
            </div>
            <Select v-model="protocol">
              <SelectTrigger :aria-label="t('Filter protokol', 'Protocol filter')"><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectItem value="all">{{ t("Semua protokol", "All protocols") }}</SelectItem>
                <SelectItem value="http">HTTP</SelectItem>
                <SelectItem value="https">HTTPS</SelectItem>
                <SelectItem value="socks5">SOCKS5</SelectItem>
              </SelectContent>
            </Select>
            <Select v-model="resultFilter">
              <SelectTrigger :aria-label="t('Filter hasil', 'Result filter')"><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectItem value="all">{{ t("Semua hasil", "All results") }}</SelectItem>
                <SelectItem value="reachable">{{ t("Lolos tes terakhir", "Last check passed") }}</SelectItem>
                <SelectItem value="failed">{{ t("Gagal", "Failed") }}</SelectItem>
                <SelectItem value="untested">{{ t("Belum diuji", "Not tested") }}</SelectItem>
              </SelectContent>
            </Select>
            <Select v-model="latencySort">
              <SelectTrigger :aria-label="t('Urutkan proxy', 'Sort proxies')"><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectItem value="import">{{ t("Urutan impor", "Import order") }}</SelectItem>
                <SelectItem value="asc">{{ t("Latensi tercepat", "Fastest latency") }}</SelectItem>
              </SelectContent>
            </Select>
            <Select v-model="copyFormat">
              <SelectTrigger :aria-label="t('Format salinan', 'Copy format')"><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectItem value="address">{{ t("Alamat", "Address") }}</SelectItem>
                <SelectItem value="curl">cURL</SelectItem>
                <SelectItem value="python">Python</SelectItem>
                <SelectItem value="browser">Browser</SelectItem>
              </SelectContent>
            </Select>
            <span class="text-xs tabular-nums text-muted-foreground">{{ filtered.length }} / {{ endpoints.length }}</span>
          </div>
          <div v-if="!filtered.length" class="rounded-lg border border-dashed px-4 py-6 text-center text-sm text-muted-foreground">
            {{ endpoints.length ? t("Tidak ada proxy yang cocok.", "No proxies match these filters.") : t("Belum ada proxy. Tambahkan alamat di atas.", "No proxies yet. Add an address above.") }}
          </div>
          <ul v-else class="divide-y overflow-hidden rounded-lg border">
            <li v-for="row in filtered" :key="row.url" class="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
              <div class="min-w-0">
                <div class="flex flex-wrap items-center gap-2">
                  <Badge variant="secondary" class="uppercase">{{ row.endpoint.protocol }}</Badge>
                  <span class="break-all font-mono text-xs">{{ row.url }}</span>
                  <Badge v-if="active === row.url" variant="outline">{{ t("Aktif", "Active") }}</Badge>
                </div>
                <p class="mt-1 text-xs text-muted-foreground">{{ resultLabel(row.url) }}</p>
                <details v-if="recentChecks(row.url).length > 1" class="mt-1 text-xs text-muted-foreground">
                  <summary class="w-fit cursor-pointer">{{ t("Riwayat 7 hari", "7-day history") }} ({{ recentChecks(row.url).length }})</summary>
                  <ul class="mt-1 grid gap-0.5 pl-3">
                    <li v-for="(item, i) in recentChecks(row.url)" :key="i">
                      {{ new Date(item.checkedAt).toLocaleString() }} · {{ item.alive ? `${item.latencyMs} ms` : (reasonLabel(item.reason) || t("Gagal", "Failed")) }}
                    </li>
                  </ul>
                </details>
              </div>
              <div class="flex shrink-0 flex-wrap items-center gap-1">
                <Button size="icon" variant="ghost" class="size-8" :title="t('Salin alamat', 'Copy address')" :aria-label="t('Salin alamat', 'Copy address')" @click="copy(row)"><ClipboardCopy class="size-4" /></Button>
                <Button size="sm" variant="outline" :disabled="busy" @click="testProxy(row)"><Activity class="size-4" /> {{ t("Uji", "Test") }}</Button>
                <Button size="sm" variant="ghost" @click="choose(row)">{{ t("Pilih untuk Exit", "Select for Exit") }} <ArrowRight class="size-4" /></Button>
                <Button size="icon" variant="ghost" class="size-8" :disabled="busy || active === row.url" :title="t('Hapus proxy', 'Remove proxy')" :aria-label="t('Hapus proxy', 'Remove proxy')" @click="remove(row)"><Trash2 class="size-4" /></Button>
              </div>
            </li>
          </ul>
        </CardContent>
      </Card>
    </TabsContent>

    <TabsContent value="exit" class="mt-0 min-w-0">
      <Card class="gap-4 py-4">
        <CardHeader class="px-4">
          <CardTitle class="flex flex-wrap items-center gap-2 text-sm">Proxy Exit
            <Badge :variant="active ? 'default' : 'secondary'">{{ active ? t("Aktif", "Active") : t("Tidak aktif", "Inactive") }}</Badge>
          </CardTitle>
          <CardDescription>{{ t("Hanya untuk pengecekan metadata versi agent (registri publik, tanpa kredensial). Jaringan OS, sesi SSH/VPN, dan trafik chat ACP tidak berubah.", "Only agent-version metadata checks use this exit (public registries, no credentials). OS networking, SSH/VPN sessions and ACP chat traffic are unchanged.") }}</CardDescription>
        </CardHeader>
        <CardContent class="grid gap-3 px-4">
          <div v-if="exitStatus" class="grid gap-1 rounded-lg border bg-muted/40 px-3 py-2 text-xs">
            <span class="break-all font-mono">{{ active }}</span>
            <span class="text-muted-foreground">{{ t("IP keluar", "Exit IP") }} · <span class="font-mono text-foreground">{{ exitStatus.exitIp }}</span> · {{ timeLabel(exitStatus.checkedAt) }}</span>
          </div>
          <div v-if="endpoints.length" class="grid min-w-0 gap-1.5">
            <Label for="proxy-exit-endpoint">{{ t("Endpoint keluar", "Exit endpoint") }}</Label>
            <Select v-model="selected" :disabled="busy">
              <SelectTrigger id="proxy-exit-endpoint" class="w-full min-w-0">
                <SelectValue :placeholder="t('Pilih proxy', 'Select a proxy')" />
              </SelectTrigger>
              <SelectContent position="popper" class="max-h-64">
                <SelectItem v-for="row in endpoints" :key="row.url" :value="row.url" class="font-mono text-xs">{{ row.url }}</SelectItem>
              </SelectContent>
            </Select>
          </div>
          <p v-else class="rounded-lg border border-dashed px-4 py-5 text-sm text-muted-foreground">{{ t("Tambahkan proxy di ProxyFinder terlebih dahulu.", "Add a proxy in ProxyFinder first.") }}</p>
          <p v-if="active" class="text-xs text-muted-foreground">
            {{ t("Jika proxy gagal, pengecekan tidak dialihkan ke koneksi langsung.", "If the proxy fails, checks do not fall back to a direct connection.") }}
          </p>
          <div class="flex flex-wrap gap-2">
            <Button v-if="active" variant="outline" size="sm" :disabled="busy" @click="disconnect"><Unplug class="size-4" /> {{ t("Putuskan", "Disconnect") }}</Button>
            <Button v-if="endpoints.length && selected !== active" size="sm" :disabled="busy || !selected" @click="connect"><Plug class="size-4" /> {{ active ? t("Ganti Exit", "Switch Exit") : t("Aktifkan Exit", "Activate Exit") }}</Button>
            <Button v-if="!active && !endpoints.length" size="sm" variant="outline" @click="tab = 'finder'"><Search class="size-4" /> {{ t("Buka ProxyFinder", "Open ProxyFinder") }}</Button>
          </div>
        </CardContent>
      </Card>
    </TabsContent>
  </Tabs>
</template>
