<script setup lang="ts">
import WorkspacePagePanel from "@/components/WorkspacePagePanel.vue";
import { computed, onActivated, ref, watch } from "vue";
import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Activity, Check, ChevronDown, ChevronLeft, ChevronRight, ClipboardCopy, ExternalLink, Globe, LoaderCircle, Minus, Plug, Plus, RefreshCw, SlidersHorizontal, Trash2, Unplug } from "@lucide/vue";
import { countries, hasFlag } from "country-flag-icons";
import "country-flag-icons/3x2/flags.css";
import { toast } from "vue-sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Combobox, ComboboxAnchor, ComboboxEmpty, ComboboxInput, ComboboxItem, ComboboxItemIndicator, ComboboxList, ComboboxTrigger, ComboboxViewport } from "@/components/ui/combobox";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Textarea } from "@/components/ui/textarea";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCaption, TableCell, TableEmpty, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { confirm } from "@/lib/confirm";
import { placeOfIp } from "@/lib/geo";
import { useSearchTarget } from "@/lib/global-search/target";
import type { SearchTarget } from "@/lib/global-search/types";
import { lang, t } from "@/lib/i18n";
import { proxyBusy as busy, proxyExitStatus as exitStatus, MAX_ENDPOINTS, type ExitStatus, proxyAgentNames, proxyBrowserNames, proxyEndpointUrl as endpointUrl, useProxyInventory, type ProxyAgent, type ProxyAgentLaunch, type ProxyBrowser, type ProxyCheck, type ProxyEndpoint, type ProxyRow } from "@/lib/proxy-apps";

type CopyFormat = "address" | "curl" | "python" | "browser";
const proxySources = {
  proxy_lister: "ProxyLister",
  proxy_scrape: "ProxyScrape",
  proxifly: "Proxifly",
} as const;
type ProxySource = keyof typeof proxySources;
interface ImportResult { entries: ProxyEndpoint[]; rejected: number; duplicates: number }
interface SourceResult {
  checks: { endpoint: ProxyEndpoint; check: ProxyCheck }[];
  rejected: number;
  duplicates: number;
  unchecked: number;
}
type SourceProgress =
  | { phase: "checking"; total: number }
  | { phase: "started"; endpoint: ProxyEndpoint }
  | { phase: "finished"; endpoint: ProxyEndpoint; check: ProxyCheck };
const props = defineProps<{ target?: SearchTarget }>();
const emit = defineEmits<{ needsUi: [active: boolean]; handled: []; openAgent: [launch: ProxyAgentLaunch] }>();
const root = ref<HTMLElement | null>(null);
const browsers = ref<{ id: ProxyBrowser; name: string }[]>([]);
const vantaBrowserAvailable = ref(false);
const agents = (Object.keys(proxyAgentNames) as ProxyAgent[]).map(id => ({ id, name: proxyAgentNames[id] }));
const launchLabel = computed(() => t("Buka lewat proxy", "Open through proxy"));
const vantaBrowserLabel = computed(() => t("Buka Browser Vanta", "Open Vanta Browser"));
const vantaBrowserProxyHint = computed(() => t(
  "Browser Vanta memerlukan proxy HTTP atau SOCKS5.",
  "Vanta Browser requires an HTTP or SOCKS5 proxy.",
));
const exitNeedsHttps = computed(() => t(
  "Proxy Exit memerlukan proxy yang lolos HTTPS.",
  "Proxy Exit requires a proxy that passes HTTPS.",
));
const protocol = ref("all");
const countryFilter = ref("all");
const resultFilter = ref("all");
const latencySort = ref("import");
const activeFilterCount = computed(() => [protocol.value !== "all", resultFilter.value !== "all", latencySort.value !== "import"].filter(Boolean).length);
const address = ref("");
const { endpoints, history, recentChecks, recordCheck } = useProxyInventory();
const checkedUrls = ref(new Set<string>());
const PAGE_SIZES = [5, 10, 25, 50];
const pageSize = ref(10);
const page = ref(1);
const error = ref("");
const notice = ref("");
const fetchingSource = ref(false);
const selectedSource = ref<ProxySource>("proxy_lister");
const selectedCountry = ref("all");
const fetchedCountry = ref<{ code: string; urls: Set<string> } | null>(null);
const checkingCountries = ref(false);
const FETCH_RESULT_LIMIT = 10;
const sourceRun = ref<ProxySource>("proxy_lister");
const sourceTotal = ref<number | null>(null);
const sourcePassed = ref(0);
const sourceFailed = ref(0);
const sourceSummary = ref("");
const sourceError = ref("");
const manualImportOpen = ref(false);
watch(() => !!address.value || fetchingSource.value || checkingCountries.value || busy.value,
  active => emit("needsUi", active), { immediate: true });
const sourceStatus = computed(() => {
  if (!fetchingSource.value) return sourceSummary.value;
  if (checkingCountries.value) return t("Memeriksa negara IP keluar…", "Verifying exit IP countries…");
  const name = proxySources[sourceRun.value];
  if (sourceTotal.value === null) return t(`Mengambil daftar dari ${name}…`, `Downloading the list from ${name}…`);
  const progress = `${sourcePassed.value + sourceFailed.value}/${sourceTotal.value}`;
  return t(
    `${name} · ${progress} diuji · ${sourcePassed.value} lolos · ${sourceFailed.value} gagal`,
    `${name} · ${progress} tested · ${sourcePassed.value} passed · ${sourceFailed.value} failed`,
  );
});
function lastCheck(url: string) { return recentChecks(url)[0]; }
function qualityTier(check?: ProxyCheck) {
  if (!check?.alive) return 2;
  return check.supportsHttps === true ? 0 : 1;
}
function measuredLatency(check?: ProxyCheck) {
  return check?.alive ? check.latencyMs : Number.MAX_SAFE_INTEGER;
}
function compareQuality(first?: ProxyCheck, second?: ProxyCheck) {
  return qualityTier(first) - qualityTier(second) || measuredLatency(first) - measuredLatency(second);
}
function isHttpOnly(url: string) {
  const check = lastCheck(url);
  return check?.alive && check.supportsHttps === false;
}
const active = computed(() => exitStatus.value ? endpointUrl(exitStatus.value.endpoint) : "");
const activeExitMeasurement = computed(() => {
  const status = exitStatus.value;
  if (!status) return null;
  const check = lastCheck(active.value);
  if (check?.alive && check.supportsHttps === true && check.checkedAt >= status.checkedAt) return check;
  return status;
});
function matchesResult(check?: ProxyCheck) {
  switch (resultFilter.value) {
    case "https": return check?.alive && check.supportsHttps === true;
    case "reachable": return check?.alive === true;
    case "failed": return check?.alive === false;
    case "untested": return !check;
    default: return true;
  }
}
const filtered = computed(() => {
  const rows = endpoints.value.filter(row => {
    if (fetchedCountry.value && !fetchedCountry.value.urls.has(row.url)) return false;
    if (protocol.value !== "all" && row.endpoint.protocol !== protocol.value) return false;
    const check = lastCheck(row.url);
    if (countryFilter.value !== "all" && countryCodeForIp(check?.alive ? check.exitIp : undefined) !== countryFilter.value) return false;
    return matchesResult(check);
  });
  if (latencySort.value === "asc") {
    rows.sort((a, b) => measuredLatency(lastCheck(a.url)) - measuredLatency(lastCheck(b.url)));
  } else if (latencySort.value === "quality") {
    rows.sort((a, b) => compareQuality(lastCheck(a.url), lastCheck(b.url)));
  }
  return rows;
});
const pages = computed(() => Math.max(1, Math.ceil(filtered.value.length / pageSize.value)));
const pageRows = computed(() => {
  const start = (page.value - 1) * pageSize.value;
  return filtered.value.slice(start, start + pageSize.value);
});
const pageExitIpsByUrl = computed(() => new Map(pageRows.value.map(({ url }) => {
  const check = lastCheck(url);
  return [url, check?.alive ? check.exitIp : undefined];
})));
const countriesByIp = ref<Record<string, string | null>>({});
const countryNames = computed(() => new Intl.DisplayNames([lang.value], { type: "region", fallback: "none" }));
const allCountries = computed(() => t("Semua negara", "All countries"));
const countryLabel = (code: string) => countryNames.value.of(code) ?? code;
const countryOptions = computed(() => countries
  .filter(code => code.length === 2)
  .map(code => ({ code, name: countryLabel(code) }))
  .sort((a, b) => a.name.localeCompare(b.name, lang.value)));
const unknownCountry = computed(() => t("Negara IP keluar belum diketahui", "Exit IP country unknown"));
const loadingFilterCountries = ref(false);
const exitIpsToResolve = computed(() => {
  const rowIps = countryFilter.value === "all"
    ? [...pageExitIpsByUrl.value.values()]
    : endpoints.value.map(({ url }) => {
        const check = lastCheck(url);
        return check?.alive ? check.exitIp : undefined;
      });
  return new Set(
    [activeExitMeasurement.value?.exitIp, ...rowIps].filter((ip): ip is string => Boolean(ip)),
  );
});
watch(exitIpsToResolve, async (ips, _, onCleanup) => {
  let cancelled = false;
  onCleanup(() => { cancelled = true; });
  const unresolved = [...ips].filter(ip => !(ip in countriesByIp.value));
  const filtering = countryFilter.value !== "all";
  loadingFilterCountries.value = filtering && unresolved.length > 0;
  const batchSize = filtering ? 4 : 1;
  for (let start = 0; start < unresolved.length && !cancelled; start += batchSize) {
    await Promise.all(unresolved.slice(start, start + batchSize).map(resolveExitCountry));
  }
  if (!cancelled) loadingFilterCountries.value = false;
}, { immediate: true });
function countryCodeForIp(ip?: string) {
  const code = ip && countriesByIp.value[ip];
  return code && hasFlag(code) ? code : undefined;
}
async function resolveExitCountry(ip: string) {
  if (ip in countriesByIp.value) return;
  try {
    const place = await placeOfIp(ip);
    countriesByIp.value[ip] = place?.countryCode?.toUpperCase() ?? null;
  } catch {
    // Network failures may be retried on the next fetch.
  }
}
const activeExitCountry = computed(() => {
  const code = countryCodeForIp(activeExitMeasurement.value?.exitIp);
  return code ? countryNames.value.of(code) ?? code : unknownCountry.value;
});
const displayRows = computed(() => pageRows.value.map(row => ({
  ...row,
  countryCode: countryCodeForIp(pageExitIpsByUrl.value.get(row.url)),
})));
const selectableUrls = computed(() => filtered.value.map(row => row.url).filter(url => url !== active.value));
const selectedForRemoval = computed(() => selectableUrls.value.filter(url => checkedUrls.value.has(url)));
const selectAllState = computed(() => {
  const count = selectedForRemoval.value.length;
  if (!count) return false;
  return count === selectableUrls.value.length ? true : "indeterminate";
});
watch(pages, count => { page.value = Math.min(page.value, count); });
watch([pageSize, latencySort], () => { page.value = 1; });
watch([protocol, countryFilter, resultFilter, fetchedCountry], () => {
  page.value = 1;
  checkedUrls.value.clear();
});
watch(selectableUrls, urls => {
  const available = new Set(urls);
  for (const url of checkedUrls.value) {
    if (!available.has(url)) checkedUrls.value.delete(url);
  }
});
function toggleAll(checked: boolean | "indeterminate") {
  checkedUrls.value = new Set(checked === true ? selectableUrls.value : []);
}
function toggleRow(url: string, checked: boolean | "indeterminate") {
  if (checked === true && url !== active.value) checkedUrls.value.add(url);
  else checkedUrls.value.delete(url);
}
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
async function openBrowser(row: ProxyRow, browser: ProxyBrowser, requireHttps = false) {
  await perform(async () => {
    const progress = new Channel<ProxyCheck>(check => recordCheck(row.url, check));
    const supportsHttps = await invoke<boolean>("proxy_open_browser", { browser, endpoint: row.endpoint, requireHttps, progress });
    toast.success(t("Browser dibuka lewat proxy", "Browser opened through proxy"), {
      description: supportsHttps
        ? `${proxyBrowserNames[browser]} · ${row.url}`
        : t("Proxy hanya lolos HTTP. Ketik alamat situs yang diawali http:// di browser.", "The proxy passed HTTP only. Enter a site address starting with http:// in the browser."),
    });
  }, t("Gagal membuka browser lewat proxy.", "Could not open the browser through the proxy."));
}
function openExitBrowser(browser: ProxyBrowser) {
  const endpoint = exitStatus.value?.endpoint;
  if (endpoint) return openBrowser({ endpoint, url: endpointUrl(endpoint) }, browser, true);
}
async function openVantaBrowser() {
  const url = active.value;
  if (!url) return;
  await perform(async () => {
    const progress = new Channel<ProxyCheck>(check => recordCheck(url, check));
    await invoke("proxy_open_vanta_browser", { progress });
  }, t("Gagal membuka Browser Vanta lewat Exit.", "Could not open Vanta Browser through Exit."));
}
async function openAgent(row: ProxyRow, agent: ProxyAgent) {
  await perform(async () => {
    const cwd = await open({ directory: true, multiple: false, title: t("Pilih folder kerja agent", "Choose an agent working folder") });
    if (cwd) emit("openAgent", { agent, cwd, endpoint: row.endpoint });
  }, t("Gagal memilih folder kerja agent.", "Could not select an agent working folder."));
}
function mergeInventory(entries: ProxyEndpoint[]) {
  const seen = new Set(endpoints.value.map(row => row.url));
  let duplicates = 0;
  let full = 0;
  const rows: ProxyRow[] = [];
  for (const endpoint of entries) {
    const url = endpointUrl(endpoint);
    if (seen.has(url)) { duplicates++; continue; }
    if (endpoints.value.length + rows.length >= MAX_ENDPOINTS) { full++; continue; }
    seen.add(url);
    rows.push({ url, endpoint });
  }
  endpoints.value.push(...rows);
  if (full) error.value = t("Daftar penuh (maks. 200 endpoint).", "The list is full (max 200 endpoints).");
  return { added: rows.length, duplicates };
}
function showAllProxies() {
  fetchedCountry.value = null;
  protocol.value = "all";
  countryFilter.value = "all";
  resultFilter.value = "all";
}
const { highlighted } = useSearchTarget(props, () => emit("handled"), target => {
  const row = endpoints.value.find(item => item.url === target.id);
  if (!row) return -1;
  const check = lastCheck(row.url);
  if (fetchedCountry.value && !fetchedCountry.value.urls.has(row.url)) fetchedCountry.value = null;
  if (protocol.value !== "all" && protocol.value !== row.endpoint.protocol) protocol.value = "all";
  if (countryFilter.value !== "all" && countryCodeForIp(check?.alive ? check.exitIp : undefined) !== countryFilter.value) countryFilter.value = "all";
  if (!matchesResult(check)) resultFilter.value = "all";
  return filtered.value.indexOf(row);
}, { root: () => root.value, reveal: index => { page.value = Math.floor(index / pageSize.value) + 1; } });
async function add() {
  const raw = address.value.trim();
  if (!raw) return;
  await perform(async () => {
    const data = await invoke<ImportResult>("proxy_import", { text: raw });
    const merged = mergeInventory(data.entries);
    const { added } = merged;
    const duplicates = data.duplicates + merged.duplicates;
    notice.value = t(`${added} ditambah · ${duplicates} duplikat · ${data.rejected} ditolak`, `${added} added · ${duplicates} duplicates · ${data.rejected} rejected`);
    if (!data.entries.length && !duplicates) error.value = t("Tidak ada alamat proxy yang valid.", "No valid proxy addresses.");
    if (added || duplicates) {
      address.value = "";
      fetchedCountry.value = null;
      resultFilter.value = "all";
      manualImportOpen.value = false;
    }
  }, t("Impor gagal.", "Import failed."));
}
async function fetchSource() {
  await perform(async () => {
    const source = selectedSource.value;
    const country = selectedCountry.value === "all" ? null : selectedCountry.value;
    const name = proxySources[source];
    sourceRun.value = source;
    fetchingSource.value = true;
    sourceTotal.value = null;
    sourcePassed.value = 0;
    sourceFailed.value = 0;
    sourceSummary.value = "";
    sourceError.value = "";
    manualImportOpen.value = false;
    let receivingProgress = true;
    try {
      const progress = new Channel<SourceProgress>(event => {
        if (!receivingProgress) return;
        if (event.phase === "checking") sourceTotal.value = event.total;
        if (event.phase === "finished") {
          if (event.check.alive) sourcePassed.value++;
          else sourceFailed.value++;
        }
      });
      const data = await invoke<SourceResult>("proxy_fetch_source", { source, country, progress });
      const passed = data.checks.filter(({ check }) => check.alive);
      const verifiedIps = new Set<string>();
      if (country) {
        for (const { check } of passed) {
          if (check.alive && check.supportsHttps === true) verifiedIps.add(check.exitIp);
        }
        if (verifiedIps.size) {
          checkingCountries.value = true;
          await Promise.all([...verifiedIps].map(resolveExitCountry));
        }
      }
      const matching = country
        ? passed.filter(({ check }) => check.alive && check.supportsHttps === true && countryCodeForIp(check.exitIp) === country)
        : passed;
      const best = matching.sort((a, b) => compareQuality(a.check, b.check)).slice(0, FETCH_RESULT_LIMIT);
      const merged = mergeInventory(best.map(({ endpoint }) => endpoint));
      const known = new Set(endpoints.value.map(row => row.url));
      for (const { endpoint, check } of data.checks) {
        const url = endpointUrl(endpoint);
        if (known.has(url)) recordCheck(url, check);
      }
      protocol.value = "all";
      countryFilter.value = "all";
      resultFilter.value = "reachable";
      latencySort.value = "quality";
      page.value = 1;
      fetchedCountry.value = country ? { code: country, urls: new Set(best.map(({ endpoint }) => endpointUrl(endpoint))) } : null;
      let summary = country
        ? t(`${matching.length} proxy dengan IP keluar ${countryLabel(country)} lolos HTTPS · ${merged.added} ditambah`,
            `${matching.length} proxies with a ${countryLabel(country)} exit IP passed HTTPS · ${merged.added} added`)
        : t(`${matching.length} dari ${name} lolos uji · ${merged.added} ditambah`, `${matching.length} from ${name} passed · ${merged.added} added`);
      if (!data.checks.length && !data.unchecked) {
        const target = country ? `${name} · ${countryLabel(country)}` : name;
        summary = t(`Tidak ada kandidat yang dapat diuji dari ${target}.`, `No candidates from ${target} could be tested.`);
      }
      const unverified = [...verifiedIps].filter(ip => !countryCodeForIp(ip)).length;
      if (unverified) {
        summary += t(` · ${unverified} IP keluar belum terverifikasi negaranya`, ` · ${unverified} exit IPs with unverified countries`);
      }
      const failed = data.checks.length - passed.length;
      const duplicates = data.duplicates + merged.duplicates;
      sourceSummary.value = `${summary} · ${t(
        `${failed} gagal · ${data.unchecked} belum selesai diuji · ${duplicates} duplikat · ${data.rejected} ditolak`,
        `${failed} failed · ${data.unchecked} not checked · ${duplicates} duplicates · ${data.rejected} rejected`,
      )}`;
    } catch (err) {
      if (err === "proxy_source_rate_limited") {
        sourceError.value = t(`${name} membatasi permintaan. Coba lagi nanti atau pilih sumber lain.`, `${name} is rate limiting requests. Try again later or choose another source.`);
      } else if (err === "proxy_source_cooldown") {
        sourceError.value = t(`Jeda pengambilan dari ${name} masih aktif. Coba lagi nanti atau pilih negara atau sumber lain.`, `The refresh cooldown for ${name} is still active. Try again later or choose a different country or source.`);
      } else if (err === "proxy_source_forbidden") {
        sourceError.value = t(`${name} menolak akses (HTTP 403). Anda dapat memilih sumber lain.`, `${name} denied access (HTTP 403). You can choose another source.`);
      } else if (err === "proxy_source_invalid") {
        sourceError.value = t(`Respons daftar ${name} tidak valid.`, `The ${name} response is invalid.`);
      } else {
        sourceError.value = t(`Daftar ${name} tidak dapat dimuat.`, `Could not load the ${name} list.`);
      }
    } finally {
      receivingProgress = false;
      fetchingSource.value = false;
      checkingCountries.value = false;
    }
  }, t("Daftar tidak dapat dimuat.", "Could not load the list."));
}
function remove(urls: string[]) {
  if (busy.value) return 0;
  const removals = new Set(urls);
  removals.delete(active.value);
  const previousCount = endpoints.value.length;
  endpoints.value = endpoints.value.filter(row => !removals.has(row.url));
  for (const url of removals) {
    checkedUrls.value.delete(url);
    delete history.value[url];
  }
  return previousCount - endpoints.value.length;
}
async function removeSelected() {
  const urls = selectedForRemoval.value;
  if (busy.value || !urls.length) return;
  const approved = await confirm({
    title: t(`Hapus ${urls.length} proxy terpilih?`, `Remove ${urls.length} selected ${urls.length === 1 ? "proxy" : "proxies"}?`),
    description: t("Riwayat uji proxy terpilih juga akan dihapus.", "Check history for the selected proxies will also be removed."),
    action: t("Hapus", "Remove"),
    destructive: true,
  });
  if (!approved) return;
  const count = remove(urls);
  if (count) {
    error.value = "";
    notice.value = t(`${count} proxy dihapus.`, `${count} ${count === 1 ? "proxy" : "proxies"} removed.`);
  }
}
function copyValue(row: ProxyRow, format: CopyFormat) {
  const url = row.endpoint.protocol === "socks5" ? row.url.replace(/^socks5:/, "socks5h:") : row.url;
  if (format === "curl") return `curl --proxy '${url}' https://example.com/`;
  if (format === "python") return `# For SOCKS: pip install 'requests[socks]'\nimport requests\nresponse = requests.get("https://example.com/", proxies={"https": ${JSON.stringify(url)}}, timeout=10)`;
  if (format === "browser") return `${t("Atur proxy manual di pengaturan browser; dukungan protokol berbeda per browser.", "Set a manual proxy in browser settings; protocol support differs by browser.")}\n${row.endpoint.protocol.toUpperCase()} · ${row.endpoint.host} · ${row.endpoint.port}`;
  return row.url;
}
async function copy(row: ProxyRow, format: CopyFormat) {
  error.value = "";
  notice.value = "";
  try {
    await navigator.clipboard.writeText(copyValue(row, format));
    notice.value = t("Disalin ke clipboard.", "Copied to clipboard.");
  } catch {
    error.value = t("Clipboard tidak tersedia. Salin alamat langsung dari daftar.", "Clipboard is unavailable. Copy the address directly from the list.");
  }
}
async function testProxy(row: ProxyRow) {
  await perform(async () => {
    const result = await invoke<ProxyCheck>("proxy_check", { endpoint: row.endpoint });
    recordCheck(row.url, result);
    if (result.alive) {
      toast.success(t("Pengujian selesai.", "Test finished."), {
        description: `${passedCheckLabel(result)} · ${result.latencyMs} ms · ${t("IP keluar", "exit IP")} ${result.exitIp}`,
      });
    } else {
      toast.error(t("Pengujian selesai.", "Test finished."), {
        description: reasonLabel(result.reason) || t("Gagal", "Failed"),
      });
    }
  }, t("Pengujian gagal.", "Test failed."));
}
async function connect(row: ProxyRow) {
  if (!lastCheck(row.url)?.alive) {
    error.value = t("Uji proxy sebelum mengaktifkannya.", "Test the proxy before activating it.");
    return;
  }
  await perform(async () => {
    try {
      const progress = new Channel<ProxyCheck>(check => recordCheck(row.url, check));
      exitStatus.value = await invoke<ExitStatus>("proxy_exit_connect", { endpoint: row.endpoint, progress });
      notice.value = t("Proxy Exit aktif.", "Proxy Exit is active.");
    } catch (err) {
      if (typeof err !== "string") throw err;
      const reason = reasonLabel(err);
      if (!reason) throw err;
      showError(reason, t("Gagal mengaktifkan Proxy Exit.", "Could not activate Proxy Exit."));
    }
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
  if (reason === "proxy_exit_requires_https") return exitNeedsHttps.value;
  if (reason === "timeout") return t("Waktu tunggu habis", "Timed out");
  if (reason === "unreachable") return t("Tidak dapat dijangkau", "Unreachable");
  if (reason === "unexpected_response") return t("Respons cek IP tidak valid", "Unexpected IP-check response");
  return "";
}
function passedCheckLabel(check: Extract<ProxyCheck, { alive: true }>) {
  if (check.supportsHttps === true) return t("Lolos HTTPS", "HTTPS passed");
  if (check.supportsHttps === false) return t("Lolos HTTP saja", "HTTP only");
  return t("HTTPS belum terverifikasi", "HTTPS unverified");
}
function resultLabel(url: string) {
  const result = lastCheck(url);
  if (!result) return t("Belum diuji", "Not tested");
  const stamp = timeLabel(result.checkedAt);
  const reason = result.alive ? "" : reasonLabel(result.reason);
  return result.alive
    ? `${passedCheckLabel(result)} · ${result.latencyMs} ms · ${stamp}${result.exitIp ? ` · ${result.exitIp}` : ""}`
    : `${t("Gagal", "Failed")}${reason ? ` · ${reason}` : ""} · ${stamp}`;
}
onActivated(() => void perform(async () => {
  for (const url of Object.keys(history.value)) {
    const recent = recentChecks(url);
    if (!recent.length) delete history.value[url];
    else if (recent.length < history.value[url].length) history.value[url] = recent;
  }
  exitStatus.value = await invoke<ExitStatus | null>("proxy_exit_status");
}, t("Status Proxy Exit tidak dapat diperiksa.", "Could not check Proxy Exit status.")));
onActivated(async () => {
  const [installed, available] = await Promise.all([
    invoke<ProxyBrowser[]>("proxy_browsers").catch(() => []),
    invoke<boolean>("proxy_browser_available").catch(() => false),
  ]);
  browsers.value = installed.map(id => ({ id, name: proxyBrowserNames[id] }));
  vantaBrowserAvailable.value = available;
});
</script>

<template>
  <div ref="root" class="grid min-w-0 gap-5" :aria-busy="busy && !fetchingSource">
    <WorkspacePagePanel title="Proxy"
      :description="t('Pilih sumber dan negara IP keluar. ProxyFinder menguji hingga 30 detik dan menyimpan hingga 10 proxy terbaik.', 'Choose a source and exit IP country. ProxyFinder tests for up to 30s and saves up to 10 top proxies.')">
      <div><Globe aria-hidden="true" /><dt>Proxy</dt><dd>{{ endpoints.length }}</dd></div>
    </WorkspacePagePanel>
    <p v-if="error" role="alert" class="rounded-md border border-destructive/30 bg-destructive/5 px-3 py-2 text-xs text-destructive">{{ error }}</p>
    <p role="status" aria-live="polite" :class="notice ? 'text-xs text-muted-foreground' : 'sr-only'">{{ notice }}</p>

    <div v-if="exitStatus || sourceStatus || sourceError" class="grid min-w-0 gap-3">
      <div v-if="activeExitMeasurement" class="flex flex-wrap items-center justify-between gap-2 rounded-lg border bg-muted/40 px-3 py-2 text-xs">
        <div class="grid min-w-0 gap-1">
          <p><span class="font-medium">Proxy Exit</span> <span class="font-mono break-all">{{ active }}</span></p>
          <p class="text-muted-foreground">
            {{ t("IP keluar saat uji HTTPS", "Exit IP from HTTPS check") }} ·
            <span class="font-mono text-foreground">{{ activeExitMeasurement.exitIp }}</span> ·
            {{ activeExitCountry }} · {{ timeLabel(activeExitMeasurement.checkedAt) }}
          </p>
          <p class="text-muted-foreground">{{ t("Vanta juga memakai Exit untuk cek versi agent.", "Vanta also uses Exit to check agent versions.") }}</p>
          <p v-if="vantaBrowserAvailable && exitStatus?.endpoint.protocol === 'https'" id="exit-browser-proxy-hint" class="text-muted-foreground">
            {{ vantaBrowserProxyHint }}
          </p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <Button
            v-if="vantaBrowserAvailable"
            size="sm"
            :disabled="busy || exitStatus?.endpoint.protocol === 'https'"
            :aria-describedby="exitStatus?.endpoint.protocol === 'https' ? 'exit-browser-proxy-hint' : undefined"
            @click="openVantaBrowser"
          >
            <Globe class="size-4" aria-hidden="true" /> {{ vantaBrowserLabel }}
          </Button>
          <DropdownMenu v-if="browsers.length || !vantaBrowserAvailable" :modal="false">
            <DropdownMenuTrigger as-child>
              <Button variant="outline" size="sm" :disabled="busy">
                <ExternalLink class="size-4" aria-hidden="true" />
                {{ vantaBrowserAvailable ? t("Browser lain", "Other browsers") : t("Buka browser lewat Exit", "Open browser through Exit") }}
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem v-for="browser in browsers" :key="browser.id" @select="openExitBrowser(browser.id)">
                {{ browser.name }}
              </DropdownMenuItem>
              <DropdownMenuItem v-if="!browsers.length" disabled>
                {{ t("Browser yang didukung tidak ditemukan", "No supported browser found") }}
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
          <Button variant="outline" size="sm" :disabled="busy" @click="disconnect">
            <Unplug class="size-4" /> {{ t("Putuskan Exit", "Disconnect Exit") }}
          </Button>
        </div>
      </div>
      <div v-if="sourceStatus || sourceError" class="min-w-0 rounded-lg border px-3 py-2 text-xs">
        <p v-if="sourceError" role="alert" class="text-destructive">{{ sourceError }}</p>
        <p v-else role="status" class="font-medium tabular-nums">{{ sourceStatus }}</p>
      </div>
    </div>

    <div v-if="fetchedCountry && (endpoints.length || !fetchingSource)" class="workspace-actions justify-between text-xs">
      <span>{{ t(`Hasil pengambilan · ${countryLabel(fetchedCountry.code)}`, `Fetch results · ${countryLabel(fetchedCountry.code)}`) }}</span>
      <Button size="sm" variant="ghost" :disabled="busy" @click="showAllProxies">
        {{ t("Tampilkan semua proxy", "Show all proxies") }}
      </Button>
    </div>

    <Collapsible v-model:open="manualImportOpen" class="grid min-w-0 gap-3">
      <div class="workspace-actions">
        <template v-if="endpoints.length">
          <Combobox v-model="countryFilter">
            <ComboboxAnchor as-child>
              <ComboboxTrigger as-child>
                <Button variant="outline" class="max-w-48" :aria-label="t('Filter negara IP keluar', 'Filter exit IP country')">
                  <Globe v-if="countryFilter === 'all'" aria-hidden="true" class="size-4" />
                  <span v-else :class="`flag:${countryFilter}`" aria-hidden="true" class="shrink-0 rounded-xs ring-1 ring-border" />
                  <span class="truncate">{{ countryFilter === "all" ? allCountries : countryLabel(countryFilter) }}</span>
                  <ChevronDown aria-hidden="true" class="size-4 shrink-0 opacity-50" />
                </Button>
              </ComboboxTrigger>
            </ComboboxAnchor>
            <ComboboxList inline align="start" class="min-w-56">
              <ComboboxInput
                :display-value="() => ''"
                :placeholder="t('Cari negara…', 'Search countries…')"
                :aria-label="t('Cari negara', 'Search countries')"
              />
              <ComboboxViewport class="max-h-64">
                <ComboboxEmpty>{{ t("Negara tidak ditemukan.", "No countries found.") }}</ComboboxEmpty>
                <ComboboxItem value="all" :text-value="allCountries">
                  <span class="flex-1">{{ allCountries }}</span>
                  <ComboboxItemIndicator><Check /></ComboboxItemIndicator>
                </ComboboxItem>
                <ComboboxItem v-for="{ code, name } in countryOptions" :key="code" :value="code" :text-value="`${name} ${code}`">
                  <span :class="`flag:${code}`" class="shrink-0 rounded-xs ring-1 ring-border" aria-hidden="true" />
                  <span class="flex-1">{{ name }}</span>
                  <ComboboxItemIndicator><Check /></ComboboxItemIndicator>
                </ComboboxItem>
              </ComboboxViewport>
            </ComboboxList>
          </Combobox>
          <DropdownMenu :modal="false">
            <DropdownMenuTrigger as-child>
              <Button variant="outline">
                <SlidersHorizontal aria-hidden="true" class="size-4" />
                {{ t("Filter", "Filters") }}<span v-if="activeFilterCount" class="text-muted-foreground">({{ activeFilterCount }})</span>
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" class="w-48">
              <DropdownMenuRadioGroup v-model="protocol" aria-labelledby="proxy-filter-protocol">
                <DropdownMenuLabel id="proxy-filter-protocol">{{ t("Protokol", "Protocol") }}</DropdownMenuLabel>
                <DropdownMenuRadioItem value="all" @select.prevent>{{ t("Semua protokol", "All protocols") }}</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="http" @select.prevent>HTTP</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="https" @select.prevent>HTTPS</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="socks5" @select.prevent>SOCKS5</DropdownMenuRadioItem>
              </DropdownMenuRadioGroup>
              <DropdownMenuSeparator />
              <DropdownMenuRadioGroup v-model="resultFilter" aria-labelledby="proxy-filter-result">
                <DropdownMenuLabel id="proxy-filter-result">{{ t("Hasil uji", "Check result") }}</DropdownMenuLabel>
                <DropdownMenuRadioItem value="all" @select.prevent>{{ t("Semua hasil", "All results") }}</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="https" @select.prevent>{{ t("Lolos HTTPS", "HTTPS passed") }}</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="reachable" @select.prevent>{{ t("Lolos tes terakhir", "Last check passed") }}</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="failed" @select.prevent>{{ t("Gagal", "Failed") }}</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="untested" @select.prevent>{{ t("Belum diuji", "Not tested") }}</DropdownMenuRadioItem>
              </DropdownMenuRadioGroup>
              <DropdownMenuSeparator />
              <DropdownMenuRadioGroup v-model="latencySort" aria-labelledby="proxy-filter-sort">
                <DropdownMenuLabel id="proxy-filter-sort">{{ t("Urutkan", "Sort by") }}</DropdownMenuLabel>
                <DropdownMenuRadioItem value="import" @select.prevent>{{ t("Urutan impor", "Import order") }}</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="quality" @select.prevent>{{ t("Kualitas terbaik", "Best quality") }}</DropdownMenuRadioItem>
                <DropdownMenuRadioItem value="asc" @select.prevent>{{ t("Latensi tercepat", "Fastest latency") }}</DropdownMenuRadioItem>
              </DropdownMenuRadioGroup>
            </DropdownMenuContent>
          </DropdownMenu>
          <span v-if="loadingFilterCountries" role="status" class="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
            <LoaderCircle aria-hidden="true" class="size-3.5 motion-safe:animate-spin" />
            {{ t("Memeriksa negara…", "Checking countries…") }}
          </span>
          <span v-else class="text-xs tabular-nums text-muted-foreground">{{ filtered.length }} / {{ endpoints.length }}</span>
        </template>

        <div class="ms-auto flex flex-wrap items-center gap-2">
          <CollapsibleTrigger as-child>
            <Button variant="outline" :disabled="busy">
              <Minus v-if="manualImportOpen" class="size-4" />
              <Plus v-else class="size-4" />
              {{ t("Impor manual", "Manual import") }}
            </Button>
          </CollapsibleTrigger>
          <Select v-model="selectedSource" :disabled="busy">
            <SelectTrigger :aria-label="t('Sumber proxy', 'Proxy source')">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-for="(name, id) in proxySources" :key="id" :value="id">{{ name }}</SelectItem>
            </SelectContent>
          </Select>
          <Combobox v-model="selectedCountry" :disabled="busy">
            <ComboboxAnchor as-child>
              <ComboboxTrigger as-child>
                <Button variant="outline" class="max-w-48" :aria-label="t('Negara IP keluar untuk pengambilan', 'Fetch exit IP country')">
                  <span class="truncate">{{ selectedCountry === "all" ? allCountries : countryLabel(selectedCountry) }}</span>
                  <ChevronDown class="size-4 opacity-50" aria-hidden="true" />
                </Button>
              </ComboboxTrigger>
            </ComboboxAnchor>
            <ComboboxList align="start" class="min-w-56">
              <ComboboxInput auto-focus :display-value="() => ''" :placeholder="t('Cari negara…', 'Search countries…')" :aria-label="t('Cari negara', 'Search countries')" />
              <ComboboxViewport class="max-h-64">
                <ComboboxEmpty>{{ t("Negara tidak ditemukan.", "No matching countries.") }}</ComboboxEmpty>
                <ComboboxItem value="all" :text-value="allCountries">
                  <span class="flex-1">{{ allCountries }}</span>
                  <ComboboxItemIndicator><Check /></ComboboxItemIndicator>
                </ComboboxItem>
                <ComboboxItem v-for="{ code, name } in countryOptions" :key="code" :value="code" :text-value="`${name} ${code}`">
                  <span class="flex-1">{{ name }}</span>
                  <ComboboxItemIndicator><Check /></ComboboxItemIndicator>
                </ComboboxItem>
              </ComboboxViewport>
            </ComboboxList>
          </Combobox>
          <Button variant="outline" :disabled="busy" @click="fetchSource">
            <LoaderCircle v-if="fetchingSource" aria-hidden="true" class="size-4 motion-safe:animate-spin" />
            <RefreshCw v-else aria-hidden="true" class="size-4" />
            {{ fetchingSource ? t("Sedang diproses…", "In progress…") : t("Ambil daftar", "Fetch list") }}
          </Button>
        </div>
      </div>
      <CollapsibleContent class="rounded-[15px] border bg-card p-4">
        <p class="mb-2 text-xs text-muted-foreground">{{ t("Impor proxy yang Anda diizinkan gunakan, satu IP publik dan port per baris, tanpa kredensial.", "Import proxies you are authorized to use, one public IP and port per line, without credentials.") }}</p>
        <form class="grid grid-cols-[minmax(0,1fr)_auto] gap-2" @submit.prevent="add">
          <Textarea v-model="address" rows="2" maxlength="16000" class="min-h-16 resize-y font-mono text-xs" placeholder="http://IP-publik:8080" :aria-label="t('Alamat proxy, satu per baris', 'Proxy addresses, one per line')" />
          <Button type="submit" size="sm" class="h-9" :disabled="busy || !address.trim()"><Plus class="size-4" /> {{ t("Impor", "Import") }}</Button>
        </form>
      </CollapsibleContent>
    </Collapsible>

    <template v-if="endpoints.length || !fetchingSource">

      <div v-if="selectedForRemoval.length" class="workspace-actions justify-between">
        <span class="text-xs text-muted-foreground">{{ t(`${selectedForRemoval.length} terpilih`, `${selectedForRemoval.length} selected`) }}</span>
        <Button size="sm" variant="destructive" :disabled="busy" @click="removeSelected"><Trash2 class="size-4" /> {{ t("Hapus terpilih", "Remove selected") }}</Button>
      </div>
      <div class="workspace-table">
        <Table v-if="filtered.length || !fetchingSource" :class="{ 'min-w-[38rem]': filtered.length }">
          <TableCaption class="sr-only">{{ t("Daftar proxy", "Proxy inventory") }}</TableCaption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col" class="w-10">
                <Checkbox
                  :model-value="selectAllState"
                  :disabled="busy || !selectableUrls.length"
                  :aria-label="t('Pilih semua proxy yang cocok dengan filter', 'Select all proxies matching filters')"
                  :title="t('Pilih semua hasil di semua halaman', 'Select all results across pages')"
                  class="data-[state=indeterminate]:border-primary data-[state=indeterminate]:bg-primary data-[state=indeterminate]:text-primary-foreground"
                  @update:model-value="toggleAll"
                >
                  <Minus v-if="selectAllState === 'indeterminate'" class="size-3.5" />
                  <Check v-else class="size-3.5" />
                </Checkbox>
              </TableHead>
              <TableHead scope="col">{{ t("Alamat proxy", "Proxy address") }}</TableHead>
              <TableHead scope="col" class="w-px text-center" :title="t('Negara IP keluar', 'Exit IP country')">{{ t("Negara", "Country") }}</TableHead>
              <TableHead scope="col">{{ t("Hasil uji", "Check result") }}</TableHead>
              <TableHead scope="col" class="text-right">{{ t("Tindakan", "Actions") }}</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            <TableRow v-for="row in displayRows" :key="row.url" :data-state="checkedUrls.has(row.url) ? 'selected' : undefined"
              :data-search-destination="highlighted === row.url || undefined" tabindex="-1"
              :class="highlighted === row.url && 'bg-accent/50'">
              <TableCell>
                <Checkbox
                  :model-value="checkedUrls.has(row.url)"
                  :disabled="busy || active === row.url"
                  :aria-label="t(`Pilih ${row.url}`, `Select ${row.url}`)"
                  @update:model-value="toggleRow(row.url, $event)"
                />
              </TableCell>
              <TableCell class="whitespace-normal">
                <div class="flex flex-wrap items-center gap-2">
                  <Badge variant="secondary" class="uppercase">{{ row.endpoint.protocol }}</Badge>
                  <span class="break-all font-mono text-xs">{{ row.url }}</span>
                  <Badge v-if="active === row.url" variant="outline">{{ t("Exit aktif", "Active Exit") }}</Badge>
                </div>
              </TableCell>
              <TableCell class="text-center">
                <span
                  v-if="row.countryCode"
                  :class="`flag:${row.countryCode}`"
                  class="rounded-xs align-middle ring-1 ring-border"
                  role="img"
                  :aria-label="countryNames.of(row.countryCode) ?? row.countryCode"
                  :title="countryNames.of(row.countryCode) ?? row.countryCode"
                />
                <span v-else class="inline-flex align-middle text-muted-foreground" role="img" :aria-label="unknownCountry" :title="unknownCountry">
                  <Globe class="size-4" aria-hidden="true" />
                </span>
              </TableCell>
              <TableCell class="text-xs whitespace-normal text-muted-foreground">
                <p>{{ resultLabel(row.url) }}</p>
                <details v-if="recentChecks(row.url).length > 1" class="mt-1">
                  <summary class="w-fit cursor-pointer">{{ t("Riwayat 7 hari", "7-day history") }} ({{ recentChecks(row.url).length }})</summary>
                  <ul class="mt-1 grid gap-0.5 pl-3">
                    <li v-for="(item, i) in recentChecks(row.url)" :key="i">
                      {{ new Date(item.checkedAt).toLocaleString() }} · {{ item.alive ? `${passedCheckLabel(item)} · ${item.latencyMs} ms` : (reasonLabel(item.reason) || t("Gagal", "Failed")) }}
                    </li>
                  </ul>
                </details>
              </TableCell>
              <TableCell class="w-px">
                <div class="flex items-center justify-end gap-1.5">
                  <DropdownMenu :modal="false">
                    <DropdownMenuTrigger as-child>
                      <Button size="icon" variant="ghost" class="size-8" :title="t('Salin proxy', 'Copy proxy')" :aria-label="t('Salin proxy', 'Copy proxy')">
                        <ClipboardCopy class="size-4" />
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end">
                      <DropdownMenuItem @select="copy(row, 'address')">{{ t("Alamat", "Address") }}</DropdownMenuItem>
                      <DropdownMenuItem @select="copy(row, 'curl')">cURL</DropdownMenuItem>
                      <DropdownMenuItem @select="copy(row, 'python')">Python</DropdownMenuItem>
                      <DropdownMenuItem @select="copy(row, 'browser')">Browser</DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                  <DropdownMenu :modal="false">
                    <DropdownMenuTrigger as-child>
                      <Button size="icon" variant="ghost" class="size-8" :disabled="busy" :title="launchLabel" :aria-label="launchLabel">
                        <ExternalLink class="size-4" aria-hidden="true" />
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end">
                      <DropdownMenuLabel>{{ launchLabel }}</DropdownMenuLabel>
                      <DropdownMenuLabel v-if="isHttpOnly(row.url)" class="max-w-56 font-normal text-muted-foreground">
                        {{ t("Browser hanya untuk situs HTTP. Agent CLI memerlukan HTTPS.", "Browser access is limited to HTTP sites. Agent CLIs require HTTPS.") }}
                      </DropdownMenuLabel>
                      <template v-if="vantaBrowserAvailable">
                        <DropdownMenuItem :disabled="active !== row.url || row.endpoint.protocol === 'https'" @select="openVantaBrowser">
                          {{ vantaBrowserLabel }}
                        </DropdownMenuItem>
                        <DropdownMenuLabel v-if="row.endpoint.protocol === 'https' || active !== row.url" class="max-w-56 font-normal text-muted-foreground">
                          {{ row.endpoint.protocol === 'https'
                            ? vantaBrowserProxyHint
                            : t("Aktifkan Exit pada proxy yang lolos HTTPS.", "Activate Exit on a proxy that passes HTTPS.") }}
                        </DropdownMenuLabel>
                      </template>
                      <DropdownMenuItem v-for="browser in browsers" :key="browser.id" @select="openBrowser(row, browser.id)">
                        {{ browser.name }}
                      </DropdownMenuItem>
                      <DropdownMenuItem v-if="!vantaBrowserAvailable && !browsers.length" disabled>
                        {{ t("Browser yang didukung tidak ditemukan", "No supported browser found") }}
                      </DropdownMenuItem>
                      <DropdownMenuSeparator />
                      <template v-if="row.endpoint.protocol !== 'socks5'">
                        <DropdownMenuLabel>{{ t("Agent CLI di terminal", "Agent CLI in terminal") }}</DropdownMenuLabel>
                        <DropdownMenuItem v-for="agent in agents" :key="agent.id" :disabled="isHttpOnly(row.url)" @select="openAgent(row, agent.id)">
                          {{ agent.name }}
                        </DropdownMenuItem>
                      </template>
                      <DropdownMenuItem v-else disabled>
                        {{ t("Agent CLI memerlukan HTTP atau HTTPS", "Agent CLI requires HTTP or HTTPS") }}
                      </DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                  <Button size="sm" variant="outline" :disabled="busy" @click="testProxy(row)"><Activity class="size-4" /> {{ t("Uji", "Test") }}</Button>
                  <Button v-if="active !== row.url && lastCheck(row.url)?.alive" size="sm" variant="secondary" :disabled="busy || isHttpOnly(row.url)" :title="isHttpOnly(row.url) ? exitNeedsHttps : undefined" @click="connect(row)">
                    <Plug class="size-4" /> {{ active ? t("Ganti Exit", "Switch Exit") : t("Aktifkan Exit", "Activate Exit") }}
                  </Button>
                  <Button size="icon" variant="ghost" class="size-8" :disabled="busy || active === row.url" :title="t('Hapus proxy', 'Remove proxy')" :aria-label="t('Hapus proxy', 'Remove proxy')" @click="remove([row.url])"><Trash2 class="size-4" /></Button>
                </div>
              </TableCell>
            </TableRow>
            <TableEmpty v-if="!filtered.length && !loadingFilterCountries" :colspan="5" class="text-muted-foreground">
              {{ endpoints.length || fetchedCountry ? t("Tidak ada proxy yang cocok.", "No proxies match these filters.") : t("Belum ada proxy.", "No proxies yet.") }}
            </TableEmpty>
          </TableBody>
        </Table>
        <nav v-if="filtered.length" class="workspace-pagination justify-between" :aria-label="t('Halaman daftar proxy', 'Proxy pages')">
          <div class="flex items-center gap-2">
            <span>{{ t("Baris per halaman", "Rows per page") }}</span>
            <Select v-model="pageSize">
              <SelectTrigger size="sm" :aria-label="t('Baris per halaman', 'Rows per page')"><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectItem v-for="size in PAGE_SIZES" :key="size" :value="size">{{ size }}</SelectItem>
              </SelectContent>
            </Select>
          </div>
          <div class="flex items-center gap-2">
            <Button size="icon-sm" variant="outline" :disabled="page === 1" :aria-label="t('Halaman sebelumnya', 'Previous page')" @click="page--"><ChevronLeft /></Button>
            <span aria-live="polite">{{ t("Halaman", "Page") }} {{ page }} / {{ pages }}</span>
            <Button size="icon-sm" variant="outline" :disabled="page === pages" :aria-label="t('Halaman berikutnya', 'Next page')" @click="page++"><ChevronRight /></Button>
          </div>
        </nav>
      </div>
    </template>
  </div>
</template>
