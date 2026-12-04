<script setup lang="ts">
import { ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { homeDir, join } from "@tauri-apps/api/path";
import { toast } from "vue-sonner";
import { useStorage } from "@vueuse/core";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
import { ChevronDown, Copy, Download, FileUp, KeyRound, Server, Upload } from "@lucide/vue";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { Profile } from "@/types";
defineProps<{ hosts: Profile[] }>();
interface PublicKey {
  path: string;
  fingerprint: string;
  public: string;
}
const card = "rounded-[15px] border bg-card";
const keys = useStorage<PublicKey[]>("vanta-public-keys", []);
const preferred = useStorage("vanta-default-key", "");
const name = ref(""),
  server = ref(""),
  message = ref(""),
  busy = ref(false);
/** Private key = file yang sama tanpa .pub; dibaca dari disk hanya saat diminta. */
async function copyKey(k: PublicKey, priv: boolean) {
  if (
    priv &&
    !(await confirm({
      title: t("Salin private key?", "Copy private key?"),
      description: t("Siapa pun yang memegang private key bisa masuk ke server Anda. Jangan bagikan.", "Anyone holding the private key can log in to your servers. Do not share it."),
      action: t("Salin", "Copy"),
      destructive: true,
    }))
  )
    return;
  try {
    await navigator.clipboard.writeText(priv ? await invoke<string>("key_text", { path: k.path, private: true }) : k.public);
    toast.success(priv ? t("Private key disalin.", "Private key copied.") : t("Public key disalin.", "Public key copied."));
  } catch (e) {
    toast.error(String(e));
  }
}
async function downloadKey(k: PublicKey, priv: boolean) {
  const file = k.path.split(/[\\/]/).pop()!;
  const dest = await save({ defaultPath: priv ? file.replace(/\.pub$/, "") : file });
  if (!dest) return;
  try {
    await invoke("export_key", { path: k.path, private: priv, dest });
    toast.success(t(`Disimpan ke ${dest}`, `Saved to ${dest}`));
  } catch (e) {
    toast.error(String(e));
  }
}
async function manage(mode: "generate" | "import" | "deploy", key?: PublicKey) {
  busy.value = true;
  message.value = "";
  try {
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
    const path = mode === "import" ? await open({
            defaultPath: await homeDir().then((h) => join(h, ".ssh")).catch(() => undefined),
            filters: [{ name: "OpenSSH public key", extensions: ["pub"] }],
          }) : "";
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
  <div class="grid gap-4">
    <!-- Buat atau impor -->
    <section :class="card" class="p-4">
      <h2 class="text-sm font-semibold">{{ t("Tambah key", "Add a key") }}</h2>
      <p class="text-xs text-muted-foreground">
        {{
          t(
            "Key baru disimpan di ~/.ssh tanpa passphrase. Untuk key berpassphrase, impor file .pub dari pasangan yang sudah ada.",
            "New keys are saved in ~/.ssh without a passphrase. For passphrase-protected keys, import the .pub file of an existing pair.",
          )
        }}
      </p>
      <form class="mt-3 flex flex-wrap items-end gap-3" @submit.prevent="manage('generate')">
        <Field class="w-64 max-w-full gap-1.5">
          <FieldLabel for="key-name">{{ t("Nama key Ed25519", "Ed25519 key name") }}</FieldLabel>
          <Input id="key-name" v-model="name" required pattern="[a-zA-Z0-9_\-]+" placeholder="id_work" spellcheck="false" />
        </Field>
        <Button type="submit" :disabled="busy || !name"><KeyRound />{{ t("Buat key", "Generate key") }}</Button>
        <Button type="button" variant="outline" :disabled="busy" @click="manage('import')"><FileUp />{{ t("Impor .pub", "Import .pub") }}</Button>
      </form>
    </section>

    <!-- Daftar key -->
    <section :class="card" class="overflow-hidden">
      <div class="flex flex-wrap items-center gap-3 border-b py-2 pr-2 pl-4">
        <h2 class="mr-auto text-sm font-semibold">
          {{ t("Public key", "Public keys") }} <span class="font-normal text-muted-foreground">· {{ keys.length }}</span>
        </h2>
        <Select v-model="server" :disabled="!hosts.length">
          <SelectTrigger class="w-64" :aria-label="t('Server untuk pemasangan', 'Deployment server')">
            <Server class="text-muted-foreground" /><SelectValue class="flex-1 text-left" :placeholder="t('Pilih server tujuan', 'Choose target server')" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-for="p in hosts" :key="p.id" :value="p.id">{{ p.name }}</SelectItem>
          </SelectContent>
        </Select>
      </div>
      <Alert v-if="message" class="m-4 w-auto"><AlertDescription>{{ message }}</AlertDescription></Alert>
      <ul v-if="keys.length">
        <li v-for="k in keys" :key="k.path" class="flex flex-wrap items-center gap-3 border-b px-4 py-2.5 last:border-0">
          <span class="grid size-9 shrink-0 place-items-center rounded-[10px] bg-secondary text-secondary-foreground"><KeyRound class="size-4" /></span>
          <div class="grid min-w-0 flex-1 gap-0.5">
            <span class="flex items-center gap-2">
              <strong class="truncate">{{ k.path.split(/[\\/]/).pop() }}</strong>
              <Badge v-if="preferred === k.path" variant="outline" class="bg-success/10 text-success">Default</Badge>
            </span>
            <code class="truncate text-xs text-muted-foreground" :title="k.fingerprint">{{ k.fingerprint }}</code>
          </div>
          <div class="flex items-center gap-1.5">
            <Button variant="ghost" size="sm" @click="preferred = preferred === k.path ? '' : k.path">
              {{ preferred === k.path ? t("Hapus default", "Unset default") : t("Jadikan default", "Set default") }}
            </Button>
            <DropdownMenu v-for="act in [
                { label: t('Salin', 'Copy'), icon: Copy, run: copyKey },
                { label: t('Unduh', 'Download'), icon: Download, run: downloadKey },
              ]" :key="act.label">
              <DropdownMenuTrigger as-child>
                <Button variant="outline" size="sm"><component :is="act.icon" />{{ act.label }}<ChevronDown class="opacity-60" /></Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem @select="act.run(k, false)">Public key</DropdownMenuItem>
                <DropdownMenuItem @select="act.run(k, true)">Private key</DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
            <Button size="sm" :disabled="busy || !server" :title="!server ? t('Pilih server dulu', 'Choose a server first') : undefined" @click="manage('deploy', k)">
              <Upload />{{ t("Pasang", "Deploy") }}
            </Button>
          </div>
        </li>
      </ul>
      <div v-else class="grid justify-items-center gap-1.5 px-4 py-8 text-center">
        <span class="grid size-12 place-items-center rounded-xl bg-secondary text-muted-foreground"><KeyRound /></span>
        <p class="font-semibold">{{ t("Belum ada public key", "No public keys yet") }}</p>
        <p class="text-sm text-muted-foreground">{{ t("Buat key baru atau impor file .pub di atas.", "Generate a new key or import a .pub file above.") }}</p>
      </div>
    </section>
  </div>
</template>
