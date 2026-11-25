<script setup lang="ts">
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import Advanced from "@/components/Advanced.vue";
import PasswordInput from "@/components/PasswordInput.vue";
import SwitchField from "@/components/SwitchField.vue";
import type { TailAccount, TailscaleProfile, TsStatus } from "@/types";

const p = defineModel<TailscaleProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });
const props = defineProps<{ accounts: TailAccount[]; status: TsStatus | null; busy: boolean }>();
const emit = defineEmits<{ addAccount: [loginServer: string] }>();

// Select reka tidak menerima nilai "", jadi "kosong" dipetakan ke NONE.
const NONE = "__none";
function orNone(key: "account_id" | "exit_node") {
  return computed({
    get: () => p.value[key] || NONE,
    set: (v: string) => (p.value[key] = v === NONE ? "" : v),
  });
}
const account = orNone("account_id");
const exitNode = orNone("exit_node");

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
  <FieldGroup>
    <Field>
      <FieldLabel for="t-account">Akun</FieldLabel>
      <div class="flex gap-2">
        <Select v-model="account">
          <SelectTrigger id="t-account" class="w-full min-w-0 flex-1">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem :value="NONE">Akun yang sedang aktif</SelectItem>
            <SelectItem v-for="a in accounts" :key="a.id" :value="a.id">
              {{ accountLabel(a) }}{{ a.selected ? " · aktif" : "" }}
            </SelectItem>
          </SelectContent>
        </Select>
        <Button type="button" variant="outline" :disabled="busy" @click="emit('addAccount', p.login_server)">
          + Akun
        </Button>
      </div>
      <FieldDescription class="text-xs">Saat Connect, Tailscale pindah ke akun ini dulu.</FieldDescription>
    </Field>

    <Field>
      <FieldLabel for="t-exit">Exit node (semua trafik internet lewat node ini)</FieldLabel>
      <Select v-model="exitNode">
        <SelectTrigger id="t-exit" class="w-full">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem :value="NONE">Tidak ada</SelectItem>
          <SelectItem v-for="n in status?.exit_nodes ?? []" :key="n.ip" :value="n.ip">
            {{ n.name }} ({{ n.ip }}){{ n.online ? "" : " · offline" }}
          </SelectItem>
          <SelectItem v-if="unknownExit" :value="unknownExit">{{ unknownExit }}</SelectItem>
        </SelectContent>
      </Select>
    </Field>

    <div class="grid gap-4 sm:grid-cols-2">
      <SwitchField
        id="t-routes"
        v-model="p.accept_routes"
        label="Akses subnet (IP lokal) di tailnet"
        description="Mis. 192.168.x.x di balik subnet router."
      />
      <SwitchField id="t-dns" v-model="p.accept_dns" label="Pakai DNS Tailscale" />
      <SwitchField
        v-if="p.exit_node"
        id="t-lan"
        v-model="p.exit_node_allow_lan"
        label="Tetap bisa akses LAN saat pakai exit node"
      />
    </div>

    <Advanced>
      <div class="grid gap-4 sm:grid-cols-2">
        <Field class="sm:col-span-2">
          <FieldLabel for="t-server">Login server untuk akun baru</FieldLabel>
          <Input id="t-server" v-model="p.login_server" placeholder="https://controlplane.tailscale.com" spellcheck="false" />
          <FieldDescription class="text-xs">Ganti untuk Headscale.</FieldDescription>
        </Field>
        <Field>
          <FieldLabel for="t-host">Hostname perangkat</FieldLabel>
          <Input id="t-host" v-model="p.hostname" spellcheck="false" />
        </Field>
        <Field>
          <FieldLabel for="t-key">Auth key (opsional)</FieldLabel>
          <PasswordInput id="t-key" v-model="secret" autocomplete="new-password" />
        </Field>
      </div>
    </Advanced>
  </FieldGroup>
</template>
