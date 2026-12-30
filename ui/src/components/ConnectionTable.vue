<script lang="ts">
// Batas baris per halaman: berlaku untuk semua tabel dan diingat di perangkat ini.
const PAGE_SIZES = [5, 10, 25, 50];
const KEY = "vanta-page-size";
const pageSize = ref(10);
try {
  const saved = Number(dbGet(KEY));
  if (PAGE_SIZES.includes(saved)) pageSize.value = saved;
} catch {
  // Penyimpanan tidak tersedia: pakai bawaan.
}
watch(pageSize, (n) => {
  try {
    dbSet(KEY, String(n));
  } catch {
    // Tetap berlaku untuk sesi ini.
  }
});

// Grup yang dilipat, juga diingat di perangkat ini.
const FOLD_KEY = "vanta-folded-groups";
const folded = ref<string[]>([]);
try {
  folded.value = JSON.parse(dbGet(FOLD_KEY) ?? "[]");
} catch {
  // Penyimpanan tidak tersedia: semua terbuka.
}
watch(folded, (v) => {
  try {
    dbSet(FOLD_KEY, JSON.stringify(v));
  } catch {
    // Tetap berlaku untuk sesi ini.
  }
});
</script>

<script setup lang="ts">
import { useTableRoot } from "@/lib/tableActions";
import TableActions from "@/components/TableActions.vue";
import { DropdownMenuItem, DropdownMenuSeparator } from "@/components/ui/dropdown-menu";
import TableFilters from "@/components/TableFilters.vue";
import { useFilter, useGroupFilter } from "@/lib/tableFilters";
import AppTooltip from "@/components/AppTooltip.vue";
import { dbGet, dbSet, useDb } from "@/lib/db";
import { computed, ref, watch } from "vue";
import { toast } from "vue-sonner";
import { ArrowDown, ArrowDownUp, ArrowUp, ArrowUpDown, ChevronLeft, ChevronRight, Copy, CopyPlus, Eye, EyeOff, Folder, Pencil, Plug, SquareTerminal, Star, Trash2, Unplug } from "@lucide/vue";
import ContextActions from "@/components/ContextActions.vue";
import KindIcon from "@/components/KindIcon.vue";
import type { MenuEntry } from "@/lib/context-menu";
import TableSearch from "@/components/TableSearch.vue";
import { useTableSearch } from "@/lib/tableSearch";
import { compareSortValues, sortRows, useTableSort } from "@/lib/tableSort";
import { useSearchTarget } from "@/lib/global-search/target";
import type { SearchTarget } from "@/lib/global-search/types";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCell, TableEmpty, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { lang, t } from "@/lib/i18n";
import { KINDS, PHASE_TEXT, VPN_KINDS, endpoint, profileConfig, subtitle, type Phase, type Profile } from "@/types";

const { query, term, matches } = useTableSearch();
const props = defineProps<{
  profiles: Profile[];
  target?: SearchTarget;
  phaseOf: (p: Profile) => Phase;
  busy: boolean;
  /** Daftar SSH terminal: tanpa filter tipe, kolom tipe, dan status. */
  ssh?: boolean;
  workspace?: boolean;
  filtered?: boolean;
  favorites?: string[];
  lastUsed?: Record<string, number>;
}>();
const emit = defineEmits<{
  handled: [];
  open: [p: Profile];
  duplicate: [p: Profile];
  connect: [p: Profile];
  disconnect: [p: Profile];
  transfer: [p: Profile];
  favorite: [id: string];
  delete: [p: Profile];
}>();

const kind = useFilter(() => t("Tipe", "Type"), () =>
  props.workspace || props.ssh ? [] : VPN_KINDS.map(value => ({ value, label: KINDS[value].label })));
const groupNames = computed(() => [...new Set(props.profiles.map((p) => p.group).filter(Boolean))].sort((a, b) => a.localeCompare(b)));

type ConnectionSortKey = "name" | "type" | "endpoint" | "status" | "lastUsed";
const PHASE_RANK: Record<Phase, number> = {
  connected: 0,
  connecting: 1,
  reconnecting: 2,
  disconnecting: 3,
  error: 4,
  disconnected: 5,
};
const { key: sortKey, descending: sortDescending, toggle: toggleSort, ariaSort, reset: resetSort } = useTableSort<ConnectionSortKey>({
  defaultDescending: ["lastUsed"],
});
function sortIcon(key: ConnectionSortKey) {
  if (sortKey.value !== key) return ArrowDownUp;
  return sortDescending.value ? ArrowDown : ArrowUp;
}
function sortValue(p: Profile, key: ConnectionSortKey) {
  switch (key) {
    case "name": return p.name;
    case "type": return KINDS[p.kind].label;
    case "endpoint": return hideEndpoints.value ? null : endpoint(p);
    case "status": return p.kind === "ssh" ? null : PHASE_RANK[props.phaseOf(p)];
    case "lastUsed": return props.lastUsed?.[p.id] || null;
  }
}
watch(() => [props.ssh, props.workspace], ([ssh, workspace]) => {
  if ((ssh && (sortKey.value === "type" || sortKey.value === "status")) || (!workspace && sortKey.value === "lastUsed")) {
    resetSort();
  }
});

const folder = useGroupFilter(() => groupNames.value);
const rows = computed(() => {
  const list = props.profiles.filter(
    (p) =>
      kind.matches(p.kind) && folder.matches(p.group) &&
      (matches(p.name, p.group, KINDS[p.kind].label) || (!hideEndpoints.value && matches(subtitle(p), endpoint(p)))),
  );
  const key = sortKey.value;
  if (key) {
    const locale = lang.value;
    return sortRows(list, (p) => sortValue(p, key), sortDescending.value, {
      locale,
      group: grouped.value ? groupOrder : undefined,
      tieBreaker: (a, b) => compareSortValues(a.name, b.name, false, locale),
    });
  }
  // Urut per grup (tanpa grup paling bawah); urutan di dalam grup tetap.
  return grouped.value ? list.sort((a, b) => groupOrder(a).localeCompare(groupOrder(b))) : list;
});
const grouped = computed(() => props.profiles.some((p) => p.group));
const groupOrder = (p: Profile) => (p.group ? "0" + p.group.toLowerCase() : "1");
/** Grup yang dilipat diganti satu penanda supaya judulnya tetap tampil. */
type Item = Profile | { group: string; folded: true };
const items = computed(() => {
  const out: Item[] = [];
  for (const p of rows.value) {
    if (!grouped.value || !folded.value.includes(p.group)) out.push(p);
    else if (out.at(-1)?.group !== p.group) out.push({ group: p.group, folded: true });
  }
  return out;
});
const groupCounts = computed(() => {
  const counts = new Map<string, number>();
  for (const r of rows.value) counts.set(r.group, (counts.get(r.group) ?? 0) + 1);
  return counts;
});
const count = (group: string) => groupCounts.value.get(group) ?? 0;
function toggleGroup(group: string) {
  folded.value = folded.value.includes(group) ? folded.value.filter((g) => g !== group) : [...folded.value, group];
}
const columns = computed(() => (props.ssh ? 3 : props.workspace ? 6 : 5));

const dateFormat = computed(() => new Intl.DateTimeFormat(lang.value, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" }));
const wanted = ref(1);
const pages = computed(() => Math.max(1, Math.ceil(items.value.length / pageSize.value)));
// Dibatasi di sini supaya halaman tetap valid saat data berkurang (mis. koneksi dihapus).
const page = computed(() => Math.min(wanted.value, pages.value));
const start = computed(() => (page.value - 1) * pageSize.value);
const pageRows = computed(() => items.value.slice(start.value, start.value + pageSize.value));
watch([term, () => kind.selected, () => folder.selected, pageSize, sortKey, sortDescending], () => (wanted.value = 1));

const tableRoot = useTableRoot();
const { highlighted } = useSearchTarget(props, () => emit("handled"), target => {
  query.value = "";
  const profile = props.profiles.find(p => p.id === target.id);
  if (!profile) return -1;
  if (!kind.matches(profile.kind)) kind.reset();
  if (!folder.matches(profile.group)) folder.reset();
  if (folded.value.includes(profile.group)) toggleGroup(profile.group);
  return items.value.findIndex(item => "id" in item && item.id === target.id);
}, {
  root: () => tableRoot.value,
  // Pilih halaman setelah perubahan filter mengembalikan tabel ke halaman pertama.
  reveal: index => { wanted.value = Math.floor(index / pageSize.value) + 1; },
});

const STATUS_TEXT: Record<Phase, string> = {
  connected: "text-success",
  connecting: "text-warning",
  reconnecting: "text-warning",
  disconnecting: "text-warning",
  error: "text-destructive",
  disconnected: "text-muted-foreground",
};

function running(p: Profile) {
  return ["connecting", "connected", "reconnecting"].includes(props.phaseOf(p));
}

function deleteLabel(p: Profile) {
  return p.kind === "ssh" ? t("Hapus profil SSH", "Delete SSH profile") : t("Hapus VPN", "Delete VPN");
}

function canDelete(p: Profile) {
  const phase = props.phaseOf(p);
  return phase === "disconnected" || phase === "error";
}

/** Sensor endpoint/IP dan login (mis. saat berbagi layar); berlaku untuk semua tabel dan diingat. */
const hideEndpoints = useDb("vanta-hide-endpoints", false);
watch(hideEndpoints, (hidden) => {
  if (hidden && sortKey.value === "endpoint") resetSort();
});
const MASK = "••••••••••";
async function copyConfig(p: Profile) {
  try {
    await navigator.clipboard.writeText(profileConfig(p));
    toast.success(t("Konfigurasi disalin", "Config copied"));
  } catch (e) {
    toast.error(String(e));
  }
}
function rowMenu(p: Profile): MenuEntry[] {
  const vpn = p.kind !== "ssh";
  const favorite = props.favorites?.includes(p.id);
  return [
    vpn && running(p)
      ? { label: "Disconnect", icon: Unplug, disabled: props.busy, action: () => emit("disconnect", p) }
      : {
          label: vpn ? "Connect" : t("Buka terminal", "Open terminal"),
          icon: vpn ? Plug : SquareTerminal,
          disabled: (props.busy && vpn) || props.phaseOf(p) === "disconnecting",
          action: () => emit("connect", p),
        },
    ...(vpn ? [] : [{ label: t("Transfer file", "Transfer files"), icon: ArrowUpDown, action: () => emit("transfer", p) }]),
    { label: "Edit", icon: Pencil, action: () => emit("open", p) },
    { label: t("Duplikat profil", "Duplicate profile"), icon: CopyPlus, action: () => emit("duplicate", p) },
    { label: t("Salin konfigurasi", "Copy config"), icon: Copy, action: () => copyConfig(p) },
    ...(props.workspace
      ? [{ label: favorite ? t("Hapus dari favorit", "Remove from favorites") : t("Tambah ke favorit", "Add to favorites"), icon: Star, action: () => emit("favorite", p.id) }]
      : []),
    "-",
    // Sama dengan halaman detail: koneksi yang masih aktif harus diputus dulu.
    { label: t("Hapus", "Delete"), icon: Trash2, destructive: true, disabled: !canDelete(p), action: () => emit("delete", p) },
  ];
}
</script>

<template>
  <div class="grid min-w-0 gap-5">
    <div ref="tableRoot" class="workspace-table @container">
      <div class="workspace-table-toolbar">
        <TableSearch v-model="query" :label="t('Cari koneksi', 'Search connections')" />
        <div class="ms-auto flex min-w-0 max-w-full flex-wrap items-center justify-end gap-2">
          <slot name="actions" />
          <TableFilters v-if="!workspace" :filters="[kind, folder]" />
          <slot name="filters" />
          <slot name="add" />
        </div>
      </div>
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead scope="col" :aria-sort="ariaSort('name')">
              <Button
                type="button"
                size="sm"
                variant="ghost"
                class="max-w-full gap-1 px-0 has-[>svg]:px-0 text-[11px] font-bold tracking-[1px] uppercase hover:bg-transparent dark:hover:bg-transparent hover:text-accent-foreground"
                @click="toggleSort('name')"
              >
                <span class="truncate">{{ t("Koneksi", "Connection") }}</span>
                <component :is="sortIcon('name')" class="size-3.5 shrink-0" :class="sortKey !== 'name' && 'text-muted-foreground'" aria-hidden="true" />
              </Button>
            </TableHead>
            <TableHead v-if="!ssh" scope="col" :aria-sort="ariaSort('type')">
              <Button
                type="button"
                size="sm"
                variant="ghost"
                class="max-w-full gap-1 px-0 has-[>svg]:px-0 text-[11px] font-bold tracking-[1px] uppercase hover:bg-transparent dark:hover:bg-transparent hover:text-accent-foreground"
                @click="toggleSort('type')"
              >
                <span class="truncate">{{ t("Tipe", "Type") }}</span>
                <component :is="sortIcon('type')" class="size-3.5 shrink-0" :class="sortKey !== 'type' && 'text-muted-foreground'" aria-hidden="true" />
              </Button>
            </TableHead>
            <TableHead scope="col" class="hidden md:table-cell" :aria-sort="ariaSort('endpoint')">
              <span class="inline-flex max-w-full items-center gap-1">
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  :disabled="hideEndpoints"
                  class="max-w-full gap-1 px-0 has-[>svg]:px-0 text-[11px] font-bold tracking-[1px] uppercase hover:bg-transparent dark:hover:bg-transparent hover:text-accent-foreground"
                  @click="toggleSort('endpoint')"
                >
                  <span class="truncate">Endpoint</span>
                  <component :is="sortIcon('endpoint')" class="size-3.5 shrink-0" :class="sortKey !== 'endpoint' && 'text-muted-foreground'" aria-hidden="true" />
                </Button>
                <AppTooltip :text="hideEndpoints ? t('Tampilkan endpoint dan login', 'Show endpoints and logins') : t('Sensor endpoint dan login', 'Hide endpoints and logins')">
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    :aria-pressed="hideEndpoints"
                    :aria-label="hideEndpoints ? t('Tampilkan endpoint dan login', 'Show endpoints and logins') : t('Sensor endpoint dan login', 'Hide endpoints and logins')"
                    @click="hideEndpoints = !hideEndpoints"
                  >
                    <component :is="hideEndpoints ? EyeOff : Eye" />
                  </Button>
                </AppTooltip>
              </span>
            </TableHead>
            <TableHead v-if="!ssh" scope="col" :aria-sort="ariaSort('status')">
              <Button
                type="button"
                size="sm"
                variant="ghost"
                class="max-w-full gap-1 px-0 has-[>svg]:px-0 text-[11px] font-bold tracking-[1px] uppercase hover:bg-transparent dark:hover:bg-transparent hover:text-accent-foreground"
                @click="toggleSort('status')"
              >
                <span class="truncate">Status</span>
                <component :is="sortIcon('status')" class="size-3.5 shrink-0" :class="sortKey !== 'status' && 'text-muted-foreground'" aria-hidden="true" />
              </Button>
            </TableHead>
            <TableHead v-if="workspace" scope="col" class="hidden xl:table-cell" :aria-sort="ariaSort('lastUsed')">
              <Button
                type="button"
                size="sm"
                variant="ghost"
                class="max-w-full gap-1 px-0 has-[>svg]:px-0 text-[11px] font-bold tracking-[1px] uppercase hover:bg-transparent dark:hover:bg-transparent hover:text-accent-foreground"
                @click="toggleSort('lastUsed')"
              >
                <span class="truncate">{{ t("Terakhir dipakai", "Last used") }}</span>
                <component :is="sortIcon('lastUsed')" class="size-3.5 shrink-0" :class="sortKey !== 'lastUsed' && 'text-muted-foreground'" aria-hidden="true" />
              </Button>
            </TableHead>
            <TableHead scope="col" class="text-right">{{ t("Aksi", "Actions") }}</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          <template v-for="(p, i) in pageRows" :key="'id' in p ? p.id : 'group:' + p.group">
          <TableRow v-if="grouped && (i === 0 || pageRows[i - 1].group !== p.group)" class="bg-muted/40 hover:bg-muted/40">
            <TableCell :colspan="columns" class="p-0 text-xs font-semibold text-muted-foreground">
              <Button
                type="button"
                variant="ghost"
                size="sm"
                class="h-auto w-full justify-start rounded-none py-2 ps-5 text-left text-xs font-semibold hover:bg-transparent hover:text-foreground"
                :aria-expanded="!folded.includes(p.group)"
                @click="toggleGroup(p.group)"
              >
                <ChevronRight class="size-3.5 transition-transform" :class="!folded.includes(p.group) && 'rotate-90'" />
                <Folder class="size-3.5" />{{ p.group || t("Tanpa grup", "No group") }}
                <span class="font-normal">· {{ count(p.group) }}</span>
              </Button>
            </TableCell>
          </TableRow>
          <ContextActions v-if="'id' in p" :items="() => rowMenu(p)">
          <TableRow class="group/row cursor-pointer" :class="highlighted === p.id && 'bg-accent/50'"
            :data-search-destination="highlighted === p.id || undefined" tabindex="-1" @click="emit('open', p)">
            <TableCell class="w-1/3 max-w-0">
              <div class="flex items-center gap-3">
                <span class="hidden @3xl:grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground">
                  <KindIcon :kind="p.kind" class="size-4" />
                </span>
                <span class="grid min-w-0 gap-0.5">
                  <span class="truncate font-semibold" :title="p.name">{{ p.name }}</span>
                  <span class="truncate text-xs text-muted-foreground" :class="hideEndpoints && 'tracking-widest select-none'">{{ hideEndpoints ? MASK : subtitle(p) }}</span>
                </span>
              </div>
            </TableCell>
            <TableCell v-if="!ssh">
              <Badge variant="outline" :class="p.kind === 'ssh' ? 'text-violet-500 dark:text-violet-300 bg-violet-500/10' : 'text-success bg-success/10'">{{ KINDS[p.kind].label }}</Badge>
            </TableCell>
            <TableCell class="hidden w-1/4 max-w-0 text-muted-foreground md:table-cell">
              <div class="flex items-center gap-1">
                <span class="truncate" :title="hideEndpoints ? undefined : endpoint(p)" :class="hideEndpoints && 'tracking-widest select-none'">{{ hideEndpoints ? MASK : endpoint(p) || "—" }}</span>
                <AppTooltip :text="t('Salin konfigurasi', 'Copy config')">
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    class="shrink-0 opacity-0 group-hover/row:opacity-100 focus-visible:opacity-100"
                    :aria-label="t('Salin konfigurasi', 'Copy config')"
                    @click.stop="copyConfig(p)"
                  >
                    <Copy />
                  </Button>
                </AppTooltip>
              </div>
            </TableCell>
            <TableCell v-if="!ssh" class="w-[14%] max-w-0 truncate text-xs" :title="p.kind === 'ssh' ? undefined : PHASE_TEXT[phaseOf(p)]" :class="STATUS_TEXT[phaseOf(p)]">{{ p.kind === "ssh" ? "—" : "● " + PHASE_TEXT[phaseOf(p)] }}</TableCell>
            <TableCell v-if="workspace" class="hidden w-[13%] max-w-0 truncate text-xs text-muted-foreground xl:table-cell">{{ lastUsed?.[p.id] ? dateFormat.format(lastUsed[p.id]) : "—" }}</TableCell>
            <TableCell>
              <TableActions :name="p.name" :inline-at="workspace ? 960 : 800">
                <template #menu>
                  <template v-for="(item, index) in rowMenu(p)" :key="index">
                    <DropdownMenuSeparator v-if="item === '-'" />
                    <DropdownMenuItem v-else :disabled="item.disabled" :variant="item.destructive ? 'destructive' : 'default'" @select="item.action?.()">
                      <component :is="item.icon" v-if="item.icon" />{{ item.label }}
                    </DropdownMenuItem>
                  </template>
                </template>
                <Button v-if="p.kind !== 'ssh' && running(p)" size="sm" variant="secondary" :disabled="busy" @click="emit('disconnect', p)">
                  Disconnect
                </Button>
                <Button
                  v-else
                  size="sm"
                  variant="secondary"
                  :disabled="(busy && p.kind !== 'ssh') || phaseOf(p) === 'disconnecting'"
                  @click="emit('connect', p)"
                >
                  {{ p.kind === 'ssh' ? t("Buka terminal", "Open terminal") : "Connect" }}
                </Button>
                <AppTooltip v-if="p.kind === 'ssh'" :text="t('Transfer file (SCP)', 'Transfer files (SCP)')">
                  <Button
                    size="icon"
                    variant="ghost"
                    class="size-8 text-muted-foreground"
                    :aria-label="`${t('Transfer file', 'Transfer files')} ${p.name}`"
                    @click="emit('transfer', p)"
                  >
                    <ArrowUpDown class="size-3.5" />
                  </Button>
                </AppTooltip>
                <AppTooltip :text="`Edit ${p.name}`">
                  <Button
                    size="icon"
                    variant="ghost"
                    class="size-8 text-muted-foreground"
                    :aria-label="`Edit ${p.name}`"
                    @click="emit('open', p)"
                  >
                    <Pencil class="size-3.5" />
                  </Button>
                </AppTooltip>
                <AppTooltip :text="t('Duplikat profil', 'Duplicate profile')">
                  <Button
                    size="icon"
                    variant="ghost"
                    class="size-8 text-muted-foreground"
                    :aria-label="`${t('Duplikat profil', 'Duplicate profile')} ${p.name}`"
                    @click="emit('duplicate', p)"
                  >
                    <CopyPlus class="size-3.5" />
                  </Button>
                </AppTooltip>
                <Button v-if="workspace" size="icon-sm" variant="ghost" :aria-pressed="favorites?.includes(p.id)" :aria-label="t('Favorit', 'Favorite') + ' ' + p.name" @click="emit('favorite', p.id)">
                  <Star :class="favorites?.includes(p.id) && 'fill-amber-400 text-amber-400'" />
                </Button>
                <AppTooltip
                  :text="canDelete(p) ? deleteLabel(p) : t('Putuskan koneksi dulu untuk menghapusnya', 'Disconnect before deleting')"
                >
                  <span class="inline-flex">
                    <Button
                      size="icon-sm"
                      variant="ghost"
                      class="text-muted-foreground hover:text-destructive"
                      :aria-label="deleteLabel(p) + ' ' + p.name"
                      :disabled="!canDelete(p)"
                      @click="emit('delete', p)"
                    >
                      <Trash2 class="size-3.5" />
                    </Button>
                  </span>
                </AppTooltip>
              </TableActions>
            </TableCell>
          </TableRow>
          </ContextActions>
          </template>
          <TableEmpty v-if="rows.length === 0" :colspan="columns" class="text-muted-foreground">
            {{
              profiles.length || (workspace && filtered)
                ? t("Tidak ada koneksi yang cocok.", "No matching connections.")
                : ssh
                  ? t("Belum ada server SSH. Klik Tambah SSH untuk mulai.", "No SSH servers yet. Click Add SSH to start.")
                  : t("Belum ada koneksi. Klik Tambah koneksi untuk mulai.", "No connections yet. Click Add connection to start.")
            }}
          </TableEmpty>
        </TableBody>
      </Table>

      <nav
        v-if="rows.length"
        :aria-label="t('Halaman tabel', 'Table pages')"
        class="workspace-pagination"
      >
        <span>{{ t("Baris per halaman", "Rows per page") }}</span>
        <Select v-model="pageSize">
          <SelectTrigger size="sm" class="text-xs" :aria-label="t('Baris per halaman', 'Rows per page')"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem v-for="n in PAGE_SIZES" :key="n" :value="n">{{ n }}</SelectItem>
          </SelectContent>
        </Select>
        <span class="mr-auto ml-2">{{ start + 1 }}–{{ start + pageRows.length }} {{ t("dari", "of") }} {{ items.length }}</span>
        <Button size="icon-sm" variant="outline" :disabled="page === 1" :aria-label="t('Halaman sebelumnya', 'Previous page')" @click="wanted = page - 1">
          <ChevronLeft />
        </Button>
        <span aria-live="polite">{{ t("Halaman", "Page") }} {{ page }} / {{ pages }}</span>
        <Button size="icon-sm" variant="outline" :disabled="page === pages" :aria-label="t('Halaman berikutnya', 'Next page')" @click="wanted = page + 1">
          <ChevronRight />
        </Button>
      </nav>
    </div>
  </div>
</template>
