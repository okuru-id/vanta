<script setup lang="ts">
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import PasswordInput from "@/components/PasswordInput.vue";
import PortField from "@/components/PortField.vue";
import type { SshProfile } from "@/types";

const p = defineModel<SshProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });
</script>

<template>
  <div class="grid gap-5">
    <div class="grid gap-4 sm:grid-cols-2">
      <div class="grid gap-1.5">
        <Label for="s-host">Host SSH</Label>
        <Input id="s-host" v-model="p.host" required placeholder="server.example.com" spellcheck="false" />
      </div>
      <div class="grid gap-1.5">
        <Label for="s-port">Port SSH</Label>
        <PortField id="s-port" v-model="p.port" />
      </div>
      <div class="grid gap-1.5">
        <Label for="s-user">User SSH</Label>
        <Input id="s-user" v-model="p.user" required spellcheck="false" />
      </div>
      <div class="grid gap-1.5">
        <Label for="s-pass">Password SSH (opsional)</Label>
        <PasswordInput id="s-pass" v-model="secret" autocomplete="new-password" />
      </div>
    </div>
    <div class="flex items-center justify-between gap-3">
      <Label for="s-auto">Sambung ulang otomatis</Label>
      <Switch id="s-auto" v-model="p.auto_reconnect" />
    </div>
    <p class="text-xs text-muted-foreground">
      Kosongkan password untuk memakai key di ~/.ssh (id_ed25519, id_ecdsa, atau id_rsa tanpa passphrase). Trafik lokal
      (localhost dan LAN) tetap tidak lewat SSH. Butuh <code>sshuttle</code> terpasang.
    </p>
  </div>
</template>
