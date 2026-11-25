<script setup lang="ts">
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Textarea } from "@/components/ui/textarea";
import PasswordInput from "@/components/PasswordInput.vue";
import SwitchField from "@/components/SwitchField.vue";
import { t } from "@/lib/i18n";
import type { WgProfile } from "@/types";

const p = defineModel<WgProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });
</script>

<template>
  <FieldGroup>
    <Field>
      <FieldLabel for="w-config">{{ t("Config WireGuard", "WireGuard config") }}</FieldLabel>
      <Textarea
        id="w-config"
        v-model="p.config"
        rows="10"
        spellcheck="false"
        class="font-mono text-xs"
        placeholder="[Interface]&#10;Address = 10.0.0.2/32&#10;DNS = 1.1.1.1&#10;&#10;[Peer]&#10;PublicKey = …&#10;Endpoint = vpn.example.com:51820&#10;AllowedIPs = 0.0.0.0/0"
      />
      <FieldDescription class="text-xs">
        {{
          t(
            "Tempel isi file .conf, atau pakai Impor config. PrivateKey otomatis dipindah ke keyring. PreUp/PostUp tidak didukung.",
            "Paste the .conf file, or use Import config. PrivateKey is moved to the keyring automatically. PreUp/PostUp are not supported.",
          )
        }}
      </FieldDescription>
    </Field>
    <Field>
      <FieldLabel for="w-key">Private key</FieldLabel>
      <PasswordInput id="w-key" v-model="secret" autocomplete="new-password" />
    </Field>
    <SwitchField id="w-auto" v-model="p.auto_reconnect" :label="t('Sambung ulang otomatis', 'Reconnect automatically')" />
    <FieldDescription class="text-xs">
      {{ t("Butuh", "Requires") }} <code>wireguard-tools</code>{{ t(", dan", ", plus") }} <code>resolvconf</code>
      {{ t("bila config memakai DNS.", "if the config sets DNS.") }}
    </FieldDescription>
  </FieldGroup>
</template>
