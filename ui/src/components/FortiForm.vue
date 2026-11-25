<script setup lang="ts">
import { computed, ref } from "vue";
import { ChevronRight } from "@lucide/vue";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import PasswordInput from "@/components/PasswordInput.vue";
import PortField from "@/components/PortField.vue";
import type { FortiProfile } from "@/types";

const p = defineModel<FortiProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });
const advanced = ref(false);

// Textarea berisi satu fingerprint per baris.
const trustedText = computed({
  get: () => p.value.trusted_certs.join("\n"),
  set: (v: string) => {
    p.value.trusted_certs = v.split("\n").map((s) => s.trim()).filter(Boolean);
  },
});
</script>

<template>
  <div class="grid gap-5">
    <div class="grid gap-4 sm:grid-cols-2">
      <div class="grid gap-1.5">
        <Label for="f-host">Host</Label>
        <Input id="f-host" v-model="p.host" required placeholder="vpn.example.com" spellcheck="false" />
      </div>
      <div class="grid gap-1.5">
        <Label for="f-port">Port</Label>
        <PortField id="f-port" v-model="p.port" />
      </div>
      <div class="grid gap-1.5">
        <Label for="f-user">Username</Label>
        <Input id="f-user" v-model="p.username" required spellcheck="false" />
      </div>
      <div class="grid gap-1.5">
        <Label for="f-pass">Password</Label>
        <PasswordInput id="f-pass" v-model="secret" autocomplete="new-password" />
      </div>
    </div>

    <div class="grid gap-3 sm:grid-cols-2">
      <div class="flex items-center justify-between gap-3">
        <Label for="f-auto">Sambung ulang otomatis</Label>
        <Switch id="f-auto" v-model="p.auto_reconnect" />
      </div>
      <div class="flex items-center justify-between gap-3">
        <div class="grid gap-0.5">
          <Label for="f-exit">Semua trafik lewat VPN</Label>
          <p class="text-xs text-muted-foreground">Laptop memakai IP kantor. Server harus mengizinkannya.</p>
        </div>
        <Switch id="f-exit" v-model="p.exit_node" />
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
    <div v-if="advanced" class="grid gap-4 rounded-md border p-4">
      <div class="grid gap-1.5">
        <Label for="f-cert">Sertifikat server tepercaya (SHA256, satu per baris)</Label>
        <Textarea id="f-cert" v-model="trustedText" rows="2" spellcheck="false" />
      </div>
      <div class="grid gap-3 sm:grid-cols-2">
        <div class="flex items-center justify-between gap-3">
          <Label for="f-routes">Pasang route dari server</Label>
          <Switch id="f-routes" v-model="p.set_routes" />
        </div>
        <div class="flex items-center justify-between gap-3">
          <Label for="f-dns">Pakai DNS kantor</Label>
          <Switch id="f-dns" v-model="p.set_dns" />
        </div>
        <div class="flex items-center justify-between gap-3">
          <Label for="f-peerdns">DNS lewat pppd (pppd-use-peerdns)</Label>
          <Switch id="f-peerdns" v-model="p.pppd_use_peerdns" />
        </div>
      </div>
    </div>
  </div>
</template>
