<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { CircleAlert, CircleCheck, LoaderCircle } from "@lucide/vue";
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
import { KINDS, type Profile, type SshAuth, type SshProfile } from "@/types";

// Dipakai untuk exit lewat SSH (sshuttle) dan SSH terminal.
const props = withDefaults(defineProps<{ vpns?: Profile[] }>(), { vpns: () => [] });
const p = defineModel<SshProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });

const NONE_VPN = "__none__";
const vpnId = computed({
  get: () => p.value.vpn_id || NONE_VPN,
  set: (v: string) => {
    p.value.vpn_id = v === NONE_VPN ? "" : v;
  },
});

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

const testing = ref(false);
const result = ref<{ ok: boolean; text: string } | null>(null);
let revision = 0;

watch(
  [() => p.value.host, () => p.value.port, () => p.value.user, () => p.value.auth, () => p.value.key_path, () => p.value.vpn_id, secret],
  () => {
    revision++;
    result.value = null;
  },
  { flush: "sync" },
);

const canTest = computed(() => !!p.value.host.trim() && !!p.value.user.trim() && p.value.port > 0 && p.value.port <= 65535);

async function testConnection() {
  if (!canTest.value || testing.value) return;
  const started = revision;
  result.value = null;
  testing.value = true;
  try {
    await invoke("ssh_test_connection", {
      ssh: {
        host: p.value.host.trim(),
        user: p.value.user.trim(),
        port: p.value.port,
        auth: p.value.auth,
        key_path: p.value.key_path.trim(),
        vpn_id: p.value.kind === "ssh" ? (p.value.vpn_id || "") : "",
      },
      secret: secret.value || null,
    });
    if (revision === started) result.value = { ok: true, text: t("Koneksi SSH berhasil.", "SSH connection successful.") };
  } catch (error) {
    if (revision === started) result.value = { ok: false, text: String(error) };
  } finally {
    testing.value = false;
  }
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
      <Field v-if="p.kind === 'ssh'" class="sm:col-span-2">
        <FieldLabel for="s-vpn">{{ t("VPN terkait (opsional)", "Linked VPN (optional)") }}</FieldLabel>
        <Select v-model="vpnId">
          <SelectTrigger id="s-vpn" class="w-full"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem :value="NONE_VPN">{{ t("Tanpa VPN", "No VPN") }}</SelectItem>
            <SelectItem v-for="vpn in props.vpns" :key="vpn.id" :value="vpn.id">
              {{ vpn.name }} ({{ KINDS[vpn.kind].label }})
            </SelectItem>
          </SelectContent>
        </Select>
        <FieldDescription class="text-xs">
          {{
            t(
              "Jika dipilih, Vanta mengaktifkan VPN ini terlebih dahulu sebelum menjalankan SSH bila belum berjalan.",
              "If selected, Vanta activates this VPN first before running SSH when it is not already running.",
            )
          }}
        </FieldDescription>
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
    <div class="flex flex-wrap items-center gap-3">
      <Button type="button" variant="outline" size="sm" :disabled="!canTest || testing" @click="testConnection">
        <LoaderCircle v-if="testing" class="animate-spin" />
        {{ testing ? t("Menguji koneksi…", "Testing connection…") : t("Uji koneksi", "Test connection") }}
      </Button>
      <p
        v-if="result"
        role="status"
        class="flex min-w-0 items-start gap-1.5 text-xs whitespace-pre-line"
        :class="result.ok ? 'text-emerald-600 dark:text-emerald-400' : 'text-destructive'"
      >
        <CircleCheck v-if="result.ok" class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
        <CircleAlert v-else class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
        <span class="break-words">{{ result.text }}</span>
      </p>
    </div>
  </FieldGroup>
</template>
