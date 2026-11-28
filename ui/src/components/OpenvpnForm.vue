<script setup lang="ts">
import { computed } from "vue";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import PasswordInput from "@/components/PasswordInput.vue";
import SwitchField from "@/components/SwitchField.vue";
import { t } from "@/lib/i18n";
import type { OvpnProfile } from "@/types";

const p = defineModel<OvpnProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });

const needsAuth = computed(() => /^\s*auth-user-pass\b/m.test(p.value.config));
</script>

<template>
  <FieldGroup>
    <Field>
      <FieldLabel for="o-config">{{ t("Config (.ovpn)", "Config (.ovpn)") }}</FieldLabel>
      <Textarea id="o-config" v-model="p.config" rows="12" spellcheck="false" class="font-mono text-xs" />
      <FieldDescription class="text-xs">
        {{
          t(
            "Tempel isi file .ovpn. Sertifikat dan key harus inline (<ca>…</ca>); Impor config melakukannya otomatis. Direktif skrip (up, script-security, plugin) tidak didukung.",
            "Paste the .ovpn file. Certificates and keys must be inline (<ca>…</ca>); Import config does this automatically. Script directives (up, script-security, plugin) are not supported.",
          )
        }}
      </FieldDescription>
    </Field>

    <div v-if="needsAuth" class="grid gap-4 sm:grid-cols-2">
      <Field>
        <FieldLabel for="o-user">Username</FieldLabel>
        <Input id="o-user" v-model="p.username" autocomplete="username" spellcheck="false" />
      </Field>
      <Field>
        <FieldLabel for="o-pass">Password</FieldLabel>
        <PasswordInput id="o-pass" v-model="secret" autocomplete="current-password" />
      </Field>
    </div>

    <SwitchField id="o-auto" v-model="p.auto_reconnect" :label="t('Sambung ulang otomatis', 'Reconnect automatically')" />
    <FieldDescription class="text-xs">{{ t("Butuh", "Requires") }} <code>openvpn</code>.</FieldDescription>
  </FieldGroup>
</template>
