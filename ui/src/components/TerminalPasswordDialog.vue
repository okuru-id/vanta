<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { LoaderCircle } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Field, FieldError, FieldLabel } from "@/components/ui/field";
import PasswordInput from "@/components/PasswordInput.vue";
import { locked, masterEnabled, masterStatus } from "@/lib/master";
import { dismissPasswordRequest, passwordRequests, type TerminalPasswordRequest } from "@/lib/terminalPassword";
import { t } from "@/lib/i18n";

type OsPasswordPromptResult = { status: "use_app" | "submitted" | "cancelled" | "unavailable" };

const request = computed(() => passwordRequests[0]);
const value = ref("");
const useSaved = ref(false);
const busy = ref(false);
const error = ref("");
const showAppDialog = ref(false);
const canUseSaved = computed(() => !!request.value?.saved && masterEnabled.value === true);
let activeOsRequest: TerminalPasswordRequest | undefined;

function cancelActiveOsPrompt() {
  const prev = activeOsRequest;
  if (!prev) return;
  activeOsRequest = undefined;
  void invoke("terminal_cancel_os_password", { session: prev.session }).catch(() => {});
}

watch([request, locked], ([current, isLocked]) => {
  value.value = error.value = "";
  useSaved.value = busy.value = false;
  if (activeOsRequest && (activeOsRequest !== current || isLocked)) {
    cancelActiveOsPrompt();
  }
  if (!current || isLocked) {
    showAppDialog.value = false;
    return;
  }
  if (activeOsRequest === current) return;

  showAppDialog.value = false;
  activeOsRequest = current;
  const masterCheck = current.saved ? masterStatus().catch(() => null) : Promise.resolve(null);
  void invoke<OsPasswordPromptResult | null>("terminal_prompt_os_password", {
    session: current.session,
    terminal: current.terminal,
    prompt: current.prompt,
  }).then(async res => {
    if (activeOsRequest === current) activeOsRequest = undefined;
    if (request.value !== current || locked.value) return;
    const status = res?.status ?? "use_app";
    if (status === "submitted" || status === "cancelled") {
      dismissPasswordRequest(current);
      return;
    }
    await masterCheck;
    if (request.value !== current || locked.value) return;
    useSaved.value = !!current.saved && masterEnabled.value === true;
    showAppDialog.value = true;
  }).catch(async err => {
    if (activeOsRequest === current) activeOsRequest = undefined;
    if (request.value !== current || locked.value) return;
    await masterCheck;
    if (request.value !== current || locked.value) return;
    useSaved.value = !!current.saved && masterEnabled.value === true;
    showAppDialog.value = true;
    const msg = String(err ?? "").trim();
    if (msg) error.value = msg;
  });
}, { immediate: true, flush: "sync" });

onUnmounted(cancelActiveOsPrompt);

async function submit() {
  const current = request.value;
  if (!current || locked.value || busy.value) return;
  busy.value = true;
  error.value = "";
  try {
    await current.send(value.value, useSaved.value);
    dismissPasswordRequest(current);
  } catch (e) {
    if (request.value === current) error.value = String(e);
  } finally {
    if (request.value === current) {
      value.value = "";
      busy.value = false;
    }
  }
}
function manual() {
  const current = request.value;
  if (!current || busy.value) return;
  dismissPasswordRequest(current);
  current.focus();
}
function toggleSaved() {
  if (!canUseSaved.value) return;
  value.value = error.value = "";
  useSaved.value = !useSaved.value;
}
</script>

<template>
  <Dialog v-if="request && !locked && showAppDialog" :key="request.session" :open="true" @update:open="open => !open && !busy && dismissPasswordRequest(request)">
    <DialogContent @pointer-down-outside.prevent>
      <form class="grid min-w-0 gap-4" @submit.prevent="submit">
        <DialogHeader>
          <DialogTitle>{{ t("Password terminal", "Terminal password") }}</DialogTitle>
          <DialogDescription class="break-words">{{ request.terminal }} · <span class="font-mono">{{ request.prompt }}</span></DialogDescription>
        </DialogHeader>
        <Field>
          <FieldLabel for="terminal-password">{{ useSaved ? t("Master password Vanta", "Vanta master password") : t("Password atau passphrase", "Password or passphrase") }}</FieldLabel>
          <PasswordInput :key="String(useSaved)" id="terminal-password" v-model="value" autocomplete="off" />
        </Field>
        <Button v-if="canUseSaved" type="button" variant="link" class="justify-self-start px-0" :disabled="busy" @click="toggleSaved">
          {{ useSaved ? t("Masukkan password SSH sendiri", "Enter SSH password instead") : t("Gunakan master password Vanta", "Use Vanta master password") }}
        </Button>
        <FieldError v-if="error">{{ error }}</FieldError>
        <DialogFooter>
          <Button type="button" variant="outline" :disabled="busy" @click="manual">{{ t("Ketik di terminal", "Type in terminal") }}</Button>
          <Button type="submit" :disabled="busy"><LoaderCircle v-if="busy" class="animate-spin" />{{ t("Kirim", "Send") }}</Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>
