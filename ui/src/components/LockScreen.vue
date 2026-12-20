<script setup lang="ts">
import { nextTick, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { LoaderCircle, LockKeyhole, TriangleAlert } from "@lucide/vue";
import AppLogo from "@/components/AppLogo.vue";
import PasswordInput from "@/components/PasswordInput.vue";
import WindowControls from "@/components/WindowControls.vue";
import { Button } from "@/components/ui/button";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import { t } from "@/lib/i18n";
import { isMac } from "@/lib/os";

/** `reset` = data terenkripsi dihapus karena password dilupakan. */
const emit = defineEmits<{ unlocked: []; reset: [] }>();

const password = ref("");
const error = ref("");
const busy = ref(false);
const forgot = ref(false);

async function unlock() {
  if (!password.value || busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await invoke("master_unlock", { password: password.value });
    password.value = "";
    emit("unlocked");
  } catch (e) {
    error.value = String(e);
    password.value = "";
    focus();
  } finally {
    busy.value = false;
  }
}

async function reset() {
  busy.value = true;
  try {
    await invoke("master_reset");
    emit("reset");
  } catch (e) {
    error.value = String(e);
    forgot.value = false;
  } finally {
    busy.value = false;
  }
}

function focus() {
  nextTick(() => document.getElementById("master-unlock")?.focus());
}
onMounted(focus);
</script>

<template>
  <div data-vanta-overlay="lock" class="fixed inset-0 z-[100] flex flex-col bg-background text-foreground">
    <div data-tauri-drag-region class="flex h-12 shrink-0 items-center" :class="isMac ? 'justify-start pl-1' : 'justify-end pr-2'">
      <WindowControls :mac="isMac" />
    </div>
    <div class="flex flex-1 items-center justify-center p-6">
      <form v-if="!forgot" class="grid w-full max-w-sm gap-6" @submit.prevent="unlock">
        <div class="grid justify-items-center gap-3 text-center">
          <AppLogo class="size-12" />
          <h1 class="text-xl font-semibold">{{ t("Vanta terkunci", "Vanta is locked") }}</h1>
          <p class="text-sm text-muted-foreground">
            {{ t("Koneksi, rahasia, dan pengaturan dienkripsi. Masukkan master password untuk membukanya.", "Connections, secrets and settings are encrypted. Enter the master password to open them.") }}
          </p>
        </div>
        <Field :data-invalid="!!error || undefined">
          <FieldLabel for="master-unlock">{{ t("Master password", "Master password") }}</FieldLabel>
          <PasswordInput id="master-unlock" v-model="password" autocomplete="current-password" />
          <FieldError v-if="error">{{ error }}</FieldError>
        </Field>
        <Button type="submit" :disabled="!password || busy">
          <LoaderCircle v-if="busy" class="animate-spin" /><LockKeyhole v-else />{{ t("Buka", "Unlock") }}
        </Button>
        <Button type="button" variant="link" class="justify-self-center text-muted-foreground" @click="forgot = true">
          {{ t("Lupa master password?", "Forgot the master password?") }}
        </Button>
      </form>
      <div v-else class="grid w-full max-w-sm gap-5">
        <div class="grid justify-items-center gap-3 text-center">
          <TriangleAlert class="size-10 text-destructive" />
          <h1 class="text-xl font-semibold">{{ t("Hapus data terenkripsi?", "Delete encrypted data?") }}</h1>
          <p class="text-sm text-muted-foreground">
            {{ t(
              "Master password tidak bisa dipulihkan. Tanpanya, koneksi, password, isi Vault, snippet, dan riwayat agent tidak bisa dibuka lagi. Menghapusnya membuat Vanta kosong kembali tanpa master password; tema dan bahasa tetap.",
              "The master password cannot be recovered. Without it, connections, passwords, Vault entries, snippets and agent history cannot be opened again. Deleting them leaves Vanta empty and without a master password; theme and language are kept.",
            ) }}
          </p>
        </div>
        <Button variant="destructive" :disabled="busy" @click="reset">
          <LoaderCircle v-if="busy" class="animate-spin" />{{ t("Hapus semua data terenkripsi", "Delete all encrypted data") }}
        </Button>
        <Button variant="outline" :disabled="busy" @click="forgot = false; focus()">{{ t("Batal", "Cancel") }}</Button>
      </div>
    </div>
  </div>
</template>
