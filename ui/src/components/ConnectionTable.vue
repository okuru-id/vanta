<script setup lang="ts">
import { computed, ref } from "vue";
import { Pencil, Search } from "@lucide/vue";
import KindIcon from "@/components/KindIcon.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Table, TableBody, TableCell, TableEmpty, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { t } from "@/lib/i18n";
import { KINDS, PHASE_TEXT, VPN_KINDS, endpoint, subtitle, type Kind, type Phase, type Profile } from "@/types";

const props = defineProps<{
  profiles: Profile[];
  phaseOf: (p: Profile) => Phase;
  busy: boolean;
  /** Daftar SSH terminal: tanpa filter tipe, kolom tipe, dan status. */
  ssh?: boolean;
}>();
const emit = defineEmits<{ open: [p: Profile]; connect: [p: Profile]; disconnect: [p: Profile] }>();

const query = ref("");
const kind = ref<"all" | Kind>("all");

const rows = computed(() => {
  const q = query.value.trim().toLowerCase();
  return props.profiles.filter(
    (p) =>
      (kind.value === "all" || p.kind === kind.value) &&
      (!q || `${p.name} ${endpoint(p)} ${subtitle(p)}`.toLowerCase().includes(q)),
  );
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
</script>

<template>
  <div class="overflow-hidden rounded-[15px] border bg-card">
    <div class="flex flex-wrap items-center gap-3 border-b p-4">
      <InputGroup class="min-w-56 flex-1 sm:max-w-80">
        <InputGroupAddon><Search /></InputGroupAddon>
        <InputGroupInput v-model="query" :aria-label="t('Cari koneksi', 'Search connections')" :placeholder="t('Cari koneksi atau server…', 'Search connections or servers…')" />
      </InputGroup>
      <Select v-if="!ssh" v-model="kind">
        <SelectTrigger :aria-label="t('Filter tipe', 'Filter type')"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="all">{{ t("Semua tipe", "All types") }}</SelectItem>
          <SelectItem v-for="k in VPN_KINDS" :key="k" :value="k">{{ KINDS[k].label }}</SelectItem>
        </SelectContent>
      </Select>
      <span class="ml-auto text-xs text-muted-foreground">{{ rows.length }} {{ t("koneksi", rows.length === 1 ? "connection" : "connections") }}</span>
    </div>

    <Table>
      <TableHeader class="bg-muted">
        <TableRow class="text-[10px] tracking-[1.2px] uppercase hover:bg-transparent [&>th]:font-bold [&>th]:text-label">
          <TableHead class="pl-5">{{ t("Koneksi", "Connection") }}</TableHead>
          <TableHead v-if="!ssh">{{ t("Tipe", "Type") }}</TableHead>
          <TableHead class="hidden md:table-cell">Endpoint</TableHead>
          <TableHead v-if="!ssh">Status</TableHead>
          <TableHead class="pr-5 text-right">{{ t("Aksi", "Actions") }}</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        <TableRow v-for="p in rows" :key="p.id" class="cursor-pointer" @click="emit('open', p)">
          <TableCell class="py-3.5 pl-5">
            <div class="flex items-center gap-3">
              <span class="grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground">
                <KindIcon :kind="p.kind" class="size-4" />
              </span>
              <span class="grid min-w-0 gap-0.5">
                <span class="truncate font-semibold">{{ p.name }}</span>
                <span class="truncate text-xs text-muted-foreground">{{ subtitle(p) }}</span>
              </span>
            </div>
          </TableCell>
          <TableCell v-if="!ssh">
            <Badge variant="outline" class="text-muted-foreground">{{ KINDS[p.kind].label }}</Badge>
          </TableCell>
          <TableCell class="hidden max-w-48 truncate text-muted-foreground md:table-cell">{{ endpoint(p) }}</TableCell>
          <TableCell v-if="!ssh" class="text-xs" :class="STATUS_TEXT[phaseOf(p)]">● {{ PHASE_TEXT[phaseOf(p)] }}</TableCell>
          <TableCell class="pr-5">
            <div class="flex items-center justify-end gap-1.5" @click.stop>
              <Button v-if="running(p)" size="sm" variant="secondary" :disabled="busy" @click="emit('disconnect', p)">
                Disconnect
              </Button>
              <Button
                v-else
                size="sm"
                variant="secondary"
                :disabled="busy || phaseOf(p) === 'disconnecting'"
                @click="emit('connect', p)"
              >
                {{ ssh ? t("Buka terminal", "Open terminal") : "Connect" }}
              </Button>
              <Button
                size="icon"
                variant="ghost"
                class="size-8 text-muted-foreground"
                :aria-label="`Edit ${p.name}`"
                :title="`Edit ${p.name}`"
                @click="emit('open', p)"
              >
                <Pencil class="size-3.5" />
              </Button>
            </div>
          </TableCell>
        </TableRow>
        <TableEmpty v-if="rows.length === 0" :colspan="ssh ? 3 : 5" class="text-muted-foreground">
          {{
            profiles.length
              ? t("Tidak ada koneksi yang cocok.", "No matching connections.")
              : ssh
                ? t("Belum ada server SSH. Klik Tambah SSH untuk mulai.", "No SSH servers yet. Click Add SSH to start.")
                : t("Belum ada koneksi. Klik Tambah koneksi untuk mulai.", "No connections yet. Click Add connection to start.")
          }}
        </TableEmpty>
      </TableBody>
    </Table>
  </div>
</template>
