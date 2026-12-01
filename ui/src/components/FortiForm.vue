<script setup lang="ts">
import { computed } from "vue";
import { Field, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import Advanced from "@/components/Advanced.vue";
import PasswordInput from "@/components/PasswordInput.vue";
import PortField from "@/components/PortField.vue";
import SwitchField from "@/components/SwitchField.vue";
import { t } from "@/lib/i18n";
import { isLinux } from "@/lib/os";
import type { FortiProfile } from "@/types";

const p = defineModel<FortiProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });

// Textarea berisi satu fingerprint per baris.
const trustedText = computed({
  get: () => p.value.trusted_certs.join("\n"),
  set: (v: string) => {
    p.value.trusted_certs = v.split("\n").map((s) => s.trim()).filter(Boolean);
  },
});
</script>

<template>
  <FieldGroup>
    <div class="grid gap-4 sm:grid-cols-2">
      <Field>
        <FieldLabel for="f-host">Host</FieldLabel>
        <Input id="f-host" v-model="p.host" required placeholder="vpn.example.com" spellcheck="false" />
      </Field>
      <Field>
        <FieldLabel for="f-port">Port</FieldLabel>
        <PortField id="f-port" v-model="p.port" />
      </Field>
      <Field>
        <FieldLabel for="f-user">Username</FieldLabel>
        <Input id="f-user" v-model="p.username" required spellcheck="false" />
      </Field>
      <Field>
        <FieldLabel for="f-pass">Password</FieldLabel>
        <PasswordInput id="f-pass" v-model="secret" autocomplete="new-password" />
      </Field>
    </div>

    <div class="grid gap-4 sm:grid-cols-2">
      <SwitchField id="f-auto" v-model="p.auto_reconnect" :label="t('Sambung ulang otomatis', 'Reconnect automatically')" />
      <SwitchField
        id="f-exit"
        v-model="p.exit_node"
        :label="t('Semua trafik lewat VPN', 'Route all traffic through VPN')"
        :description="t('Laptop memakai IP kantor. Server harus mengizinkannya.', 'Your laptop uses the office IP. The server must allow it.')"
      />
    </div>

    <Advanced>
      <FieldGroup>
        <Field>
          <FieldLabel for="f-cert">{{ t("Sertifikat server tepercaya (SHA256, satu per baris)", "Trusted server certificates (SHA256, one per line)") }}</FieldLabel>
          <Textarea id="f-cert" v-model="trustedText" rows="2" spellcheck="false" />
        </Field>
        <div class="grid gap-4 sm:grid-cols-2">
          <SwitchField id="f-routes" v-model="p.set_routes" :label="t('Pasang route dari server', 'Install routes from server')" />
          <SwitchField id="f-dns" v-model="p.set_dns" :label="t('Pakai DNS kantor', 'Use office DNS')" />
          <SwitchField v-if="isLinux" id="f-peerdns" v-model="p.pppd_use_peerdns" :label="t('DNS lewat pppd (pppd-use-peerdns)', 'DNS through pppd (pppd-use-peerdns)')" />
        </div>
      </FieldGroup>
    </Advanced>
  </FieldGroup>
</template>
