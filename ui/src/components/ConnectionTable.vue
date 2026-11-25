<script setup lang="ts">
import { computed, ref } from "vue";
import { Pencil, Search } from "@lucide/vue";
import KindIcon from "@/components/KindIcon.vue";
import { KINDS, PHASE_TEXT, endpoint, subtitle, type Kind, type Phase, type Profile } from "@/types";

const props = defineProps<{
  profiles: Profile[];
  phaseOf: (p: Profile) => Phase;
  busy: boolean;
}>();
const emit = defineEmits<{ open: [p: Profile]; connect: [p: Profile]; disconnect: [p: Profile] }>();

const query = ref("");
const kind = ref<"" | Kind>("");

const rows = computed(() => {
  const q = query.value.trim().toLowerCase();
  return props.profiles.filter(
    (p) =>
      (!kind.value || p.kind === kind.value) &&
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
      <label class="flex h-10 min-w-56 flex-1 items-center gap-2 rounded-[9px] border border-input px-3 sm:max-w-80">
        <Search class="size-4 shrink-0 text-muted-foreground" />
        <input
          v-model="query"
          aria-label="Cari koneksi"
          placeholder="Cari koneksi atau server…"
          class="w-full bg-transparent text-sm outline-none placeholder:text-muted-foreground"
        />
      </label>
      <select
        v-model="kind"
        aria-label="Filter tipe"
        class="h-10 rounded-[9px] border border-input bg-muted px-3 text-sm outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        <option value="">Semua tipe</option>
        <option v-for="(meta, k) in KINDS" :key="k" :value="k">{{ meta.label }}</option>
      </select>
      <span class="ml-auto text-xs text-muted-foreground">{{ rows.length }} koneksi</span>
    </div>

    <table class="w-full text-sm">
      <thead class="bg-muted text-left text-[10px] font-bold tracking-[1.2px] text-label uppercase">
        <tr>
          <th class="px-5 py-3.5">Koneksi</th>
          <th class="px-3 py-3.5">Tipe</th>
          <th class="hidden px-3 py-3.5 md:table-cell">Endpoint</th>
          <th class="px-3 py-3.5">Status</th>
          <th class="px-5 py-3.5 text-right">Aksi</th>
        </tr>
      </thead>
      <tbody>
        <tr
          v-for="p in rows"
          :key="p.id"
          class="cursor-pointer border-t transition-colors hover:bg-muted/50"
          @click="emit('open', p)"
        >
          <td class="px-5 py-3.5">
            <div class="flex items-center gap-3">
              <span class="grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground">
                <KindIcon :kind="p.kind" class="size-4" />
              </span>
              <span class="grid min-w-0 gap-0.5">
                <span class="truncate font-semibold">{{ p.name }}</span>
                <span class="truncate text-xs text-muted-foreground">{{ subtitle(p) }}</span>
              </span>
            </div>
          </td>
          <td class="px-3 py-3.5">
            <span class="rounded-md border border-input px-2 py-1 text-[10px] font-semibold whitespace-nowrap text-muted-foreground">
              {{ KINDS[p.kind].label }}
            </span>
          </td>
          <td class="hidden max-w-48 truncate px-3 py-3.5 text-muted-foreground md:table-cell">{{ endpoint(p) }}</td>
          <td class="px-3 py-3.5 text-xs whitespace-nowrap" :class="STATUS_TEXT[phaseOf(p)]">
            ● {{ PHASE_TEXT[phaseOf(p)] }}
          </td>
          <td class="px-5 py-3.5">
            <div class="flex items-center justify-end gap-1.5" @click.stop>
              <button
                v-if="running(p)"
                type="button"
                class="rounded-[7px] border border-input bg-secondary px-3 py-1.5 text-xs font-bold hover:brightness-110 disabled:opacity-50"
                :disabled="busy"
                @click="emit('disconnect', p)"
              >
                Disconnect
              </button>
              <button
                v-else
                type="button"
                class="rounded-[7px] border border-input bg-secondary px-3 py-1.5 text-xs font-bold hover:brightness-110 disabled:opacity-50"
                :disabled="busy || phaseOf(p) === 'disconnecting'"
                @click="emit('connect', p)"
              >
                Connect
              </button>
              <button
                type="button"
                class="grid size-8 place-items-center rounded-[7px] text-muted-foreground hover:bg-secondary hover:text-foreground"
                :aria-label="`Edit ${p.name}`"
                :title="`Edit ${p.name}`"
                @click="emit('open', p)"
              >
                <Pencil class="size-3.5" />
              </button>
            </div>
          </td>
        </tr>
        <tr v-if="rows.length === 0">
          <td colspan="5" class="px-5 py-10 text-center text-muted-foreground">
            {{ profiles.length ? "Tidak ada koneksi yang cocok." : "Belum ada koneksi. Klik Tambah koneksi untuk mulai." }}
          </td>
        </tr>
      </tbody>
    </table>
  </div>
</template>
