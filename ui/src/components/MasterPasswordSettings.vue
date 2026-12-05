<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import { KeyRound, LoaderCircle, LockKeyhole, Trash2 } from "@lucide/vue";
import PasswordInput from "@/components/PasswordInput.vue";
import SettingRow from "@/components/SettingRow.vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";
import { flushDb } from "@/lib/db";
import { t } from "@/lib/i18n";
import { lockNow, masterEnabled, masterStatus } from "@/lib/master";

const MIN = 8;
/** Dialog yang terbuka: pasang, ganti, atau lepas master password. */
const mode = ref<"enable" | "change" | "disable" | null>(null);
const current = ref("");
const next = ref("");
const repeat = ref("");
const error = ref("");
const busy = ref(false);

onMounted(masterStatus);

const title = computed(() => ({
  enable: t("Pasang master password", "Set a master password"),
  change: t("Ganti master password", "Change the master password"),
  disable: t("Lepas master password", "Remove the master password"),
})[mode.value ?? "enable"]);

const problem = computed(() => {
  if (mode.value === "disable") return "";
  if (next.value && next.value.length < MIN) return t(`Minimal ${MIN} karakter.`, `At least ${MIN} characters.`);
  if (repeat.value && repeat.value !== next.value) return t("Password tidak sama.", "The passwords do not match.");
  return "";
});
const ready = computed(() => {
  if (busy.value || problem.value) return false;
  if (mode.value !== "enable" && !current.value) return false;
  return mode.value === "disable" || (next.value.length >= MIN && next.value === repeat.value);
});

function open(m: NonNullable<typeof mode.value>) {
  current.value = next.value = repeat.value = error.value = "";
  mode.value = m;
}

async function submit() {
  if (!ready.value) return;
  busy.value = true;
  error.value = "";
  try {
    // Perubahan yang belum tersimpan ikut dienkripsi atau dibuka.
    await flushDb();
    if (mode.value === "enable") await invoke("master_enable", { password: next.value });
    else if (mode.value === "change") await invoke("master_change", { old: current.value, new: next.value });
    else await invoke("master_disable", { password: current.value });
    toast.success(
      mode.value === "enable" ? t("Master password terpasang; data sudah dienkripsi", "Master password set; your data is now encrypted")
      : mode.value === "change" ? t("Master password diganti", "Master password changed")
      : t("Master password dilepas; data disimpan tanpa enkripsi", "Master password removed; data is stored unencrypted"),
    );
    mode.value = null;
    await masterStatus();
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
    current.value = next.value = repeat.value = "";
  }
}
</script>

<template>
  <SettingRow
    id="pref-master"
    :label="t('Master password', 'Master password')"
    :description="masterEnabled
      ? t('Koneksi, rahasia, Vault, snippet, dan riwayat agent di vanta.db dienkripsi. Vanta meminta password ini setiap kali dibuka.', 'Connections, secrets, Vault entries, snippets and agent history in vanta.db are encrypted. Vanta asks for this password every time it starts.')
      : t('Enkripsi koneksi, rahasia, Vault, snippet, dan riwayat agent di vanta.db dengan password yang diminta setiap kali Vanta dibuka.', 'Encrypt connections, secrets, Vault entries, snippets and agent history in vanta.db with a password Vanta asks for every time it starts.')"
  >
    <div v-if="masterEnabled" class="flex flex-wrap gap-2">
      <Button id="pref-master" variant="outline" @click="lockNow"><LockKeyhole />{{ t("Kunci sekarang", "Lock now") }}</Button>
      <Button variant="outline" @click="open('change')"><KeyRound />{{ t("Ganti", "Change") }}</Button>
      <Button variant="outline" class="text-destructive hover:text-destructive" @click="open('disable')"><Trash2 />{{ t("Lepas", "Remove") }}</Button>
    </div>
    <Button v-else id="pref-master" variant="outline" class="justify-self-start" :disabled="masterEnabled === null" @click="open('enable')">
      <LockKeyhole />{{ t("Pasang master password", "Set master password") }}
    </Button>
  </SettingRow>

  <Dialog :open="mode !== null" @update:open="(v) => !v && !busy && (mode = null)">
    <DialogContent>
      <form class="grid gap-5" @submit.prevent="submit">
        <DialogHeader>
          <DialogTitle>{{ title }}</DialogTitle>
          <DialogDescription>
            <template v-if="mode === 'enable'">
              {{ t(
                "Password ini tidak bisa dipulihkan. Bila lupa, data terenkripsi hanya bisa dihapus. Koneksi VPN dan terminal yang sedang berjalan tidak terputus.",
                "This password cannot be recovered. If you forget it, the encrypted data can only be deleted. Running VPN connections and terminals are not interrupted.",
              ) }}
            </template>
            <template v-else-if="mode === 'change'">
              {{ t("Data tidak perlu dienkripsi ulang; hanya kuncinya yang dibungkus password baru.", "Your data is not re-encrypted; only its key is wrapped with the new password.") }}
            </template>
            <template v-else>
              {{ t("Semua data disimpan lagi tanpa enkripsi di vanta.db, yang hanya bisa dibaca akun kamu.", "All data is stored unencrypted again in vanta.db, which only your account can read.") }}
            </template>
          </DialogDescription>
        </DialogHeader>
        <Field v-if="mode !== 'enable'">
          <FieldLabel for="master-current">{{ t("Master password sekarang", "Current master password") }}</FieldLabel>
          <PasswordInput id="master-current" v-model="current" autocomplete="current-password" />
        </Field>
        <template v-if="mode !== 'disable'">
          <Field>
            <FieldLabel for="master-new">{{ mode === "change" ? t("Password baru", "New password") : t("Master password", "Master password") }}</FieldLabel>
            <PasswordInput id="master-new" v-model="next" autocomplete="new-password" />
            <FieldDescription>{{ t(`Minimal ${MIN} karakter. Frasa beberapa kata lebih mudah diingat dan lebih kuat.`, `At least ${MIN} characters. A phrase of several words is easier to remember and stronger.`) }}</FieldDescription>
          </Field>
          <Field>
            <FieldLabel for="master-repeat">{{ t("Ulangi password", "Repeat the password") }}</FieldLabel>
            <PasswordInput id="master-repeat" v-model="repeat" autocomplete="new-password" />
          </Field>
        </template>
        <FieldError v-if="problem || error">{{ problem || error }}</FieldError>
        <DialogFooter>
          <Button type="button" variant="outline" :disabled="busy" @click="mode = null">{{ t("Batal", "Cancel") }}</Button>
          <Button type="submit" :variant="mode === 'disable' ? 'destructive' : 'default'" :disabled="!ready">
            <LoaderCircle v-if="busy" class="animate-spin" />{{ title }}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>
