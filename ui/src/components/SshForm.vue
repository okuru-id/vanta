<script setup lang="ts">
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import PasswordInput from "@/components/PasswordInput.vue";
import PortField from "@/components/PortField.vue";
import SwitchField from "@/components/SwitchField.vue";
import { t } from "@/lib/i18n";
import type { SshProfile } from "@/types";

const p = defineModel<SshProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });
</script>

<template>
  <FieldGroup>
    <div class="grid gap-4 sm:grid-cols-2">
      <Field>
        <FieldLabel for="s-host">{{ t("Host SSH", "SSH host") }}</FieldLabel>
        <Input id="s-host" v-model="p.host" required placeholder="server.example.com" spellcheck="false" />
      </Field>
      <Field>
        <FieldLabel for="s-port">{{ t("Port SSH", "SSH port") }}</FieldLabel>
        <PortField id="s-port" v-model="p.port" />
      </Field>
      <Field>
        <FieldLabel for="s-user">{{ t("User SSH", "SSH user") }}</FieldLabel>
        <Input id="s-user" v-model="p.user" required spellcheck="false" />
      </Field>
      <Field>
        <FieldLabel for="s-pass">{{ t("Password SSH (opsional)", "SSH password (optional)") }}</FieldLabel>
        <PasswordInput id="s-pass" v-model="secret" autocomplete="new-password" />
      </Field>
    </div>
    <SwitchField id="s-auto" v-model="p.auto_reconnect" :label="t('Sambung ulang otomatis', 'Reconnect automatically')" />
    <FieldDescription class="text-xs">
      {{
        t(
          "Kosongkan password untuk memakai key di ~/.ssh (id_ed25519, id_ecdsa, atau id_rsa tanpa passphrase). Trafik lokal (localhost dan LAN) tetap tidak lewat SSH.",
          "Leave the password empty to use a key in ~/.ssh (id_ed25519, id_ecdsa or id_rsa without passphrase). Local traffic (localhost and LAN) stays off SSH.",
        )
      }}
      {{ t("Butuh", "Requires") }} <code>sshuttle</code>.
    </FieldDescription>
  </FieldGroup>
</template>
