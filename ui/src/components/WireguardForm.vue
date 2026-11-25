<script setup lang="ts">
import { computed } from "vue";
import { Field, FieldDescription, FieldGroup, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import Advanced from "@/components/Advanced.vue";
import PasswordInput from "@/components/PasswordInput.vue";
import SwitchField from "@/components/SwitchField.vue";
import { t } from "@/lib/i18n";
import type { WgProfile } from "@/types";

const p = defineModel<WgProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });

// Form ini membaca dan menulis langsung ke teks config (format .conf), jadi
// config mentah di "Lanjutan" dan isian form selalu sama.
type Section = { name: string; entries: [string, string][] };

function parse(conf: string): Section[] {
  const out: Section[] = [];
  for (const raw of conf.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const head = line.match(/^\[(\w+)\]$/);
    if (head) out.push({ name: head[1], entries: [] });
    else if (out.length && line.includes("=")) {
      const i = line.indexOf("=");
      out[out.length - 1].entries.push([line.slice(0, i).trim(), line.slice(i + 1).trim()]);
    }
  }
  return out;
}

function serialize(secs: Section[]) {
  return secs.map((s) => [`[${s.name}]`, ...s.entries.map(([k, v]) => `${k} = ${v}`)].join("\n")).join("\n\n") + "\n";
}

const sections = computed(() => parse(p.value.config));
const peerCount = computed(() => sections.value.filter((s) => s.name.toLowerCase() === "peer").length);

/** Nilai `key` di [Interface] (peer = false) atau [Peer] pertama (peer = true). */
function field(peer: boolean, key: string) {
  const name = peer ? "Peer" : "Interface";
  const find = (secs: Section[]) => secs.find((s) => s.name.toLowerCase() === name.toLowerCase());
  return computed({
    get: () => find(sections.value)?.entries.find(([k]) => k.toLowerCase() === key.toLowerCase())?.[1] ?? "",
    set: (v: string) => {
      const secs = parse(p.value.config);
      if (!find(secs)) {
        const sec = { name, entries: [] };
        if (peer) secs.push(sec);
        else secs.unshift(sec);
      }
      const sec = find(secs)!;
      const i = sec.entries.findIndex(([k]) => k.toLowerCase() === key.toLowerCase());
      const val = v.trim();
      if (!val) {
        if (i >= 0) sec.entries.splice(i, 1);
      } else if (i >= 0) sec.entries[i][1] = val;
      else sec.entries.push([key, val]);
      p.value.config = serialize(secs);
    },
  });
}

const address = field(false, "Address");
const dns = field(false, "DNS");
const mtu = field(false, "MTU");
const listenPort = field(false, "ListenPort");
const publicKey = field(true, "PublicKey");
const presharedKey = field(true, "PresharedKey");
const endpoint = field(true, "Endpoint");
const allowedIps = field(true, "AllowedIPs");
const keepalive = field(true, "PersistentKeepalive");

/** Config mentah; PrivateKey yang ikut ditempel dipindah ke kolom private key. */
const raw = computed({
  get: () => p.value.config,
  set: (v: string) => {
    const m = v.match(/^\s*PrivateKey\s*=\s*(\S+)\s*$/im);
    if (m) secret.value = m[1];
    p.value.config = v.replace(/^\s*PrivateKey\s*=.*$\n?/gim, "");
  },
});
</script>

<template>
  <FieldGroup>
    <FieldSet>
      <FieldLegend variant="label">{{ t("Perangkat ini (Interface)", "This device (Interface)") }}</FieldLegend>
      <div class="grid gap-4 sm:grid-cols-2">
        <Field>
          <FieldLabel for="w-key">Private key</FieldLabel>
          <PasswordInput id="w-key" v-model="secret" autocomplete="new-password" />
        </Field>
        <Field>
          <FieldLabel for="w-addr">{{ t("Alamat", "Address") }}</FieldLabel>
          <Input id="w-addr" v-model="address" placeholder="10.0.0.2/32" spellcheck="false" />
        </Field>
        <Field>
          <FieldLabel for="w-dns">DNS</FieldLabel>
          <Input id="w-dns" v-model="dns" placeholder="1.1.1.1" spellcheck="false" />
          <FieldDescription class="text-xs">{{ t("Opsional. Butuh resolvconf.", "Optional. Requires resolvconf.") }}</FieldDescription>
        </Field>
      </div>
    </FieldSet>

    <FieldSet>
      <FieldLegend variant="label">{{ t("Server (Peer)", "Server (Peer)") }}</FieldLegend>
      <FieldDescription v-if="peerCount > 1" class="text-xs">
        {{
          t(
            `Config ini punya ${peerCount} peer; form hanya mengubah peer pertama. Peer lain bisa diubah di config mentah (Lanjutan).`,
            `This config has ${peerCount} peers; the form edits only the first. Edit the others in the raw config (Advanced).`,
          )
        }}
      </FieldDescription>
      <div class="grid gap-4 sm:grid-cols-2">
        <Field>
          <FieldLabel for="w-pub">Public key</FieldLabel>
          <Input id="w-pub" v-model="publicKey" spellcheck="false" />
        </Field>
        <Field>
          <FieldLabel for="w-endpoint">Endpoint</FieldLabel>
          <Input id="w-endpoint" v-model="endpoint" placeholder="vpn.example.com:51820" spellcheck="false" />
        </Field>
        <Field>
          <FieldLabel for="w-allowed">Allowed IPs</FieldLabel>
          <Input id="w-allowed" v-model="allowedIps" placeholder="10.0.0.0/24" spellcheck="false" />
          <FieldDescription class="text-xs">
            {{ t("0.0.0.0/0, ::/0 = semua trafik internet lewat VPN.", "0.0.0.0/0, ::/0 = all internet traffic through the VPN.") }}
          </FieldDescription>
        </Field>
        <Field>
          <FieldLabel for="w-keepalive">Persistent keepalive</FieldLabel>
          <Input id="w-keepalive" v-model="keepalive" inputmode="numeric" placeholder="25" spellcheck="false" />
          <FieldDescription class="text-xs">{{ t("Detik. Opsional; isi 25 bila di balik NAT.", "Seconds. Optional; use 25 behind NAT.") }}</FieldDescription>
        </Field>
      </div>
    </FieldSet>

    <SwitchField id="w-auto" v-model="p.auto_reconnect" :label="t('Sambung ulang otomatis', 'Reconnect automatically')" />

    <Advanced>
      <FieldGroup>
        <div class="grid gap-4 sm:grid-cols-3">
          <Field>
            <FieldLabel for="w-psk">Preshared key</FieldLabel>
            <PasswordInput id="w-psk" v-model="presharedKey" autocomplete="off" />
          </Field>
          <Field>
            <FieldLabel for="w-mtu">MTU</FieldLabel>
            <Input id="w-mtu" v-model="mtu" inputmode="numeric" placeholder="1420" />
          </Field>
          <Field>
            <FieldLabel for="w-port">Listen port</FieldLabel>
            <Input id="w-port" v-model="listenPort" inputmode="numeric" placeholder="51820" />
          </Field>
        </div>
        <Field>
          <FieldLabel for="w-config">{{ t("Config mentah (.conf)", "Raw config (.conf)") }}</FieldLabel>
          <Textarea id="w-config" v-model="raw" rows="8" spellcheck="false" class="font-mono text-xs" />
          <FieldDescription class="text-xs">
            {{
              t(
                "Tempel isi file .conf di sini untuk mengisi form sekaligus. PostUp/PreUp tidak didukung.",
                "Paste a .conf file here to fill the form at once. PostUp/PreUp are not supported.",
              )
            }}
          </FieldDescription>
        </Field>
      </FieldGroup>
    </Advanced>
    <FieldDescription class="text-xs">{{ t("Butuh", "Requires") }} <code>wireguard-tools</code>.</FieldDescription>
  </FieldGroup>
</template>
