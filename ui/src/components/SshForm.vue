<script setup lang="ts">
import { computed } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { homeDir, join } from "@tauri-apps/api/path";
import { Button } from "@/components/ui/button";
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import PasswordInput from "@/components/PasswordInput.vue";
import PortField from "@/components/PortField.vue";
import SwitchField from "@/components/SwitchField.vue";
import { t } from "@/lib/i18n";
import { isLinux } from "@/lib/os";
import type { SshAuth, SshProfile } from "@/types";

// Dipakai untuk exit lewat SSH (sshuttle) dan SSH terminal.
const p = defineModel<SshProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });

// Satu kolom rahasia dipakai bergantian; simpan per mode supaya password tidak jadi passphrase.
const other: Record<SshAuth, string> = { password: "", key: "" };
const auth = computed({
  get: () => p.value.auth,
  set: (v: SshAuth) => {
    other[p.value.auth] = secret.value;
    p.value.auth = v;
    secret.value = other[v];
  },
});

async function pickKey() {
  // Mulai di ~/.ssh, tempat key biasanya disimpan.
  const defaultPath = await homeDir().then((h) => join(h, ".ssh")).catch(() => undefined);
  const path = await open({ title: t("Pilih private key", "Choose a private key"), multiple: false, directory: false, defaultPath });
  if (path) p.value.key_path = path;
}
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
        <FieldLabel for="s-auth">{{ t("Login dengan", "Log in with") }}</FieldLabel>
        <Select v-model="auth">
          <SelectTrigger id="s-auth" class="w-full"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem value="password">Password</SelectItem>
            <SelectItem value="key">{{ t("Key SSH", "SSH key") }}</SelectItem>
          </SelectContent>
        </Select>
      </Field>
      <Field v-if="p.auth === 'key'">
        <FieldLabel for="s-key">{{ t("File private key", "Private key file") }}</FieldLabel>
        <div class="flex gap-2">
          <Input id="s-key" v-model="p.key_path" class="min-w-0 flex-1" placeholder="~/.ssh/id_ed25519" spellcheck="false" />
          <Button type="button" variant="outline" @click="pickKey">{{ t("Pilih…", "Browse…") }}</Button>
        </div>
      </Field>
      <Field>
        <FieldLabel for="s-pass">
          {{ p.auth === "key" ? t("Passphrase key (opsional)", "Key passphrase (optional)") : t("Password SSH (opsional)", "SSH password (optional)") }}
        </FieldLabel>
        <PasswordInput id="s-pass" :key="p.auth" v-model="secret" autocomplete="new-password" />
      </Field>
    </div>
    <template v-if="p.kind === 'ssh_exit'">
      <SwitchField id="s-auto" v-model="p.auto_reconnect" :label="t('Sambung ulang otomatis', 'Reconnect automatically')" />
      <FieldDescription class="text-xs">
        {{
          p.auth === "key"
            ? t(
                "Kosongkan file key untuk memakai id_ed25519, id_ecdsa, atau id_rsa di ~/.ssh. Isi passphrase bila key memakainya.",
                "Leave the key file empty to use id_ed25519, id_ecdsa or id_rsa in ~/.ssh. Enter the passphrase if the key has one.",
              )
            : t(
                "Password kosong = pakai key bawaan di ~/.ssh tanpa passphrase.",
                "Empty password = use a default key in ~/.ssh without a passphrase.",
              )
        }}
        {{ t("Trafik lokal (localhost dan LAN) tetap tidak lewat SSH.", "Local traffic (localhost and LAN) stays off SSH.") }}
        <template v-if="isLinux">{{ t("Butuh", "Requires") }} <code>sshuttle</code>.</template>
        <template v-else>
          {{
            t(
              "DNS ditanyakan ke 1.1.1.1 lewat server SSH. Login interaktif (keyboard-interactive, OTP) belum didukung.",
              "DNS goes to 1.1.1.1 through the SSH server. Interactive login (keyboard-interactive, OTP) is not supported yet.",
            )
          }}
        </template>
      </FieldDescription>
    </template>
    <FieldDescription v-else class="text-xs">
      {{
        p.auth === "key"
          ? t(
              "Kosongkan file key untuk memakai key bawaan di ~/.ssh atau ssh-agent. Passphrase kosong = ditanya di terminal bila perlu.",
              "Leave the key file empty to use the default keys in ~/.ssh or ssh-agent. Empty passphrase = asked in the terminal if needed.",
            )
          : t(
              "Password kosong = ditanya di terminal. Kosongkan juga bila server meminta kode OTP.",
              "Empty password = asked in the terminal. Also leave it empty if the server asks for an OTP code.",
            )
      }}
      {{ t("Pengaturan di ~/.ssh/config tidak dipakai.", "Settings in ~/.ssh/config are not used.") }}
    </FieldDescription>
  </FieldGroup>
</template>
