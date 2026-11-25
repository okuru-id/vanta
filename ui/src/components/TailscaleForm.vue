<script setup lang="ts">
import { computed, ref } from "vue";
import { ChevronRight } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import PasswordInput from "@/components/PasswordInput.vue";
import type { TailAccount, TailscaleProfile, TsStatus } from "@/types";

const p = defineModel<TailscaleProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });
const props = defineProps<{ accounts: TailAccount[]; status: TsStatus | null; busy: boolean }>();
const emit = defineEmits<{ addAccount: [loginServer: string] }>();
const advanced = ref(false);

const selectClass =
  "h-9 w-full rounded-md border border-input bg-transparent px-3 text-sm shadow-xs outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 dark:bg-input/30";

function accountLabel(a: TailAccount) {
  const name = a.account || a.nickname;
  return a.tailnet && a.tailnet !== name ? `${name} (${a.tailnet})` : name;
}

const unknownExit = computed(() => {
  const e = p.value.exit_node;
  return e && !(props.status?.exit_nodes ?? []).some((n) => n.ip === e) ? e : "";
});
</script>

<template>
  <div class="grid gap-5">
    <div class="grid gap-1.5">
      <Label for="t-account">Akun</Label>
      <div class="flex gap-2">
        <select id="t-account" v-model="p.account_id" :class="selectClass">
          <option value="">Akun yang sedang aktif</option>
          <option v-for="a in accounts" :key="a.id" :value="a.id">
            {{ accountLabel(a) }}{{ a.selected ? " · aktif" : "" }}
          </option>
        </select>
        <Button type="button" variant="outline" :disabled="busy" @click="emit('addAccount', p.login_server)">
          + Akun
        </Button>
      </div>
      <p class="text-xs text-muted-foreground">Saat Connect, Tailscale pindah ke akun ini dulu.</p>
    </div>

    <div class="grid gap-1.5">
      <Label for="t-exit">Exit node (semua trafik internet lewat node ini)</Label>
      <select id="t-exit" v-model="p.exit_node" :class="selectClass">
        <option value="">Tidak ada</option>
        <option v-for="n in status?.exit_nodes ?? []" :key="n.ip" :value="n.ip">
          {{ n.name }} ({{ n.ip }}){{ n.online ? "" : " · offline" }}
        </option>
        <option v-if="unknownExit" :value="unknownExit">{{ unknownExit }}</option>
      </select>
    </div>

    <div class="grid gap-3 sm:grid-cols-2">
      <div class="flex items-center justify-between gap-3">
        <div class="grid gap-0.5">
          <Label for="t-routes">Akses subnet (IP lokal) di tailnet</Label>
          <p class="text-xs text-muted-foreground">Mis. 192.168.x.x di balik subnet router.</p>
        </div>
        <Switch id="t-routes" v-model="p.accept_routes" />
      </div>
      <div class="flex items-center justify-between gap-3">
        <Label for="t-dns">Pakai DNS Tailscale</Label>
        <Switch id="t-dns" v-model="p.accept_dns" />
      </div>
      <div v-if="p.exit_node" class="flex items-center justify-between gap-3">
        <Label for="t-lan">Tetap bisa akses LAN saat pakai exit node</Label>
        <Switch id="t-lan" v-model="p.exit_node_allow_lan" />
      </div>
    </div>

    <button
      type="button"
      class="flex items-center gap-1 self-start text-sm text-muted-foreground hover:text-foreground"
      @click="advanced = !advanced"
    >
      <ChevronRight class="size-4 transition-transform" :class="advanced ? 'rotate-90' : ''" />
      Lanjutan
    </button>
    <div v-if="advanced" class="grid gap-4 rounded-md border p-4 sm:grid-cols-2">
      <div class="grid gap-1.5 sm:col-span-2">
        <Label for="t-server">Login server untuk akun baru</Label>
        <Input id="t-server" v-model="p.login_server" placeholder="https://controlplane.tailscale.com" spellcheck="false" />
        <p class="text-xs text-muted-foreground">Ganti untuk Headscale.</p>
      </div>
      <div class="grid gap-1.5">
        <Label for="t-host">Hostname perangkat</Label>
        <Input id="t-host" v-model="p.hostname" spellcheck="false" />
      </div>
      <div class="grid gap-1.5">
        <Label for="t-key">Auth key (opsional)</Label>
        <PasswordInput id="t-key" v-model="secret" autocomplete="new-password" />
      </div>
    </div>
  </div>
</template>
