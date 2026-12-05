<script setup lang="ts">
import { ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { LoaderCircle } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import PasswordInput from "@/components/PasswordInput.vue";
import { masterEnabled, masterStatus } from "@/lib/master";
import { t } from "@/lib/i18n";

/** Sesi SSH yang sedang menunggu password sudo; 0 = dialog tertutup. */
const session = defineModel<number>({ default: 0 });
const props = defineProps<{ id: string }>();
const emit = defineEmits<{ done: [] }>();

const master = ref("");
const error = ref("");
const busy = ref(false);

watch(session, (s) => {
  if (!s) return;
  master.value = "";
  error.value = "";
  masterStatus();
});

function close() {
  session.value = 0;
  emit("done");
}

async function submit() {
  busy.value = true;
  error.value = "";
  try {
    await invoke("ssh_sudo_password", { session: session.value, id: props.id, master: master.value });
    close();
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <Dialog :open="!!session" @update:open="(v) => !v && !busy && close()">
    <DialogContent>
      <form class="grid gap-5" @submit.prevent="submit">
        <DialogHeader>
          <DialogTitle>{{ t("Isi password sudo?", "Fill in the sudo password?") }}</DialogTitle>
          <DialogDescription>{{ masterEnabled
            ? t("Server meminta password sudo. Masukkan master password untuk mengisinya dengan password yang tersimpan di profil ini.", "The server asks for the sudo password. Enter the master password to fill it in with the password saved in this profile.")
            : t("Server meminta password sudo. Isi dengan password yang tersimpan di profil ini?", "The server asks for the sudo password. Fill it in with the password saved in this profile?") }}</DialogDescription>
        </DialogHeader>
        <Field v-if="masterEnabled">
          <FieldLabel for="sudo-master">Master password</FieldLabel>
          <PasswordInput id="sudo-master" v-model="master" autocomplete="current-password" />
        </Field>
        <FieldError v-if="error">{{ error }}</FieldError>
        <DialogFooter>
          <Button type="button" variant="outline" :disabled="busy" @click="close">{{ t("Ketik sendiri", "Type it myself") }}</Button>
          <Button type="submit" :disabled="busy || (!!masterEnabled && !master)">
            <LoaderCircle v-if="busy" class="animate-spin" />{{ t("Isi password", "Fill in password") }}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>
