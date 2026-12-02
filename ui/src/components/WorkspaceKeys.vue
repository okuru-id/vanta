<script setup lang="ts">
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useStorage } from "@vueuse/core";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { Profile } from "@/types";
defineProps<{ hosts: Profile[] }>();
interface PublicKey {
  path: string;
  fingerprint: string;
  public: string;
}
const keys = useStorage<PublicKey[]>("vanta-public-keys", []);
const preferred = useStorage("vanta-default-key", "");
const name = ref(""),
  server = ref(""),
  message = ref(""),
  busy = ref(false);
async function manage(mode: "generate" | "import" | "deploy" | "copy", key?: PublicKey) {
  busy.value = true;
  message.value = "";
  try {
    if (mode === "copy") {
      await navigator.clipboard.writeText(key!.public);
      message.value = t("Public key disalin.", "Public key copied.");
      return;
    }
    if (mode === "deploy") {
      if (
        !(await confirm({
          title: t("Pasang public key?", "Deploy public key?"),
          description: key!.fingerprint,
          action: t("Pasang", "Deploy"),
        }))
      )
        return;
      await invoke("deploy_key", { server: server.value, path: key!.path });
      message.value = t("Public key terpasang.", "Public key deployed.");
      return;
    }
    const path = mode === "import" ? await open({ filters: [{ name: "OpenSSH public key", extensions: ["pub"] }] }) : "";
    if (mode === "import" && !path) return;
    const item = await invoke<PublicKey>(mode === "generate" ? "generate_key" : "inspect_key", { name: name.value, path });
    keys.value = [item, ...keys.value.filter((k) => k.path !== item.path)];
    name.value = "";
  } catch (e) {
    message.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>
<template>
  <section class="workspace-tool">
    <form class="tool-form" @submit.prevent="manage('generate')">
      <label
        >{{ t("Nama key Ed25519", "Ed25519 key name")
        }}<input v-model="name" required pattern="[a-zA-Z0-9_\-]+" placeholder="id_work"
      /></label>
      <Button :disabled="busy || !name">{{ t("Buat key", "Generate key") }}</Button>
      <Button type="button" variant="outline" :disabled="busy" @click="manage('import')">{{
        t("Impor .pub", "Import .pub")
      }}</Button>
      <p class="basis-full">
        {{
          t(
            "Key baru disimpan di ~/.ssh tanpa passphrase. Untuk key berpassphrase, impor file .pub dari pasangan yang sudah ada.",
            "New keys are saved in ~/.ssh without a passphrase. For passphrase-protected keys, import the .pub file of an existing pair.",
          )
        }}
      </p>
    </form>
    <div class="flex items-center gap-2.5 text-sm">
      {{ t("Server untuk pemasangan", "Deployment server") }}
      <Select v-model="server" :disabled="!hosts.length">
        <SelectTrigger class="w-72" :aria-label="t('Server untuk pemasangan', 'Deployment server')">
          <SelectValue :placeholder="t('Pilih server SSH', 'Choose an SSH server')" />
        </SelectTrigger>
        <SelectContent>
          <SelectItem v-for="p in hosts" :key="p.id" :value="p.id">{{ p.name }}</SelectItem>
        </SelectContent>
      </Select>
    </div>
    <p v-if="message" role="status">{{ message }}</p>
    <article v-for="k in keys" :key="k.path" class="tool-row">
      <div class="min-w-0 flex-1">
        <strong>{{ k.path.split(/[\\/]/).pop() }}</strong
        ><small class="break-all">{{ k.fingerprint }}</small>
      </div>
      <Button
        variant="outline"
        size="sm"
        :aria-pressed="preferred === k.path"
        @click="preferred = preferred === k.path ? '' : k.path"
        >{{ preferred === k.path ? "✓ " : "" }}Default</Button
      >
      <Button variant="outline" size="sm" :disabled="busy" @click="manage('copy', k)">{{ t("Salin", "Copy") }}</Button>
      <Button size="sm" :disabled="busy || !server" @click="manage('deploy', k)">{{ t("Pasang", "Deploy") }}</Button>
    </article>
    <p v-if="!keys.length">{{ t("Belum ada public key terdaftar.", "No public keys registered.") }}</p>
  </section>
</template>
