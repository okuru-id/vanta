<script setup lang="ts">
import { Check, Download, LoaderCircle } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Badge } from "@/components/ui/badge";
import KindIcon from "@/components/KindIcon.vue";
import { t } from "@/lib/i18n";
import { isLinux } from "@/lib/os";
import { KINDS, UNAVAILABLE_VPN_KINDS, VPN_KINDS, type Kind } from "@/types";

interface RequiredApp {
  kind: Kind;
  package: string;
  installed: boolean;
}

defineProps<{
  apps: Partial<Record<Kind, RequiredApp>>;
  installing: Kind | "";
}>();

const emit = defineEmits<{
  pick: [kind: Kind];
  install: [app: RequiredApp];
}>();

const connectionKinds: Kind[] = ["ssh", ...VPN_KINDS];
</script>

<template>
  <section class="p-6" aria-labelledby="connection-kind-title">
    <h2 id="connection-kind-title" class="text-xl font-bold">{{ t("Tambah koneksi", "Add connection") }}</h2>
    <p class="mt-1 text-sm text-muted-foreground">{{
      isLinux
        ? t("Pilih tipe koneksi. Jika aplikasi yang diperlukan belum terpasang, klik Install. Pemasangan meminta izin admin dan progresnya tampil di Log.", "Choose a connection type. If its app is missing, click Install. Installation asks for admin permission and shows progress in the Log.")
        : t("Pilih tipe koneksi. Jika aplikasi yang diperlukan belum terpasang, klik Install untuk membuka halaman unduhan.", "Choose a connection type. If its app is missing, click Install to open the download page.")
    }}</p>

    <div class="mt-5 grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
      <div v-for="kind in connectionKinds" :key="kind" class="relative flex flex-col gap-3 rounded-xl border p-4 transition-colors hover:border-primary hover:bg-accent">
        <button
          type="button"
          class="grid content-start gap-2 text-left outline-none after:absolute after:inset-0 after:rounded-xl focus-visible:after:ring-2 focus-visible:after:ring-ring"
          @click="emit('pick', kind)"
        >
          <span class="grid size-9 place-items-center rounded-[10px] bg-secondary"><KindIcon :kind="kind" class="size-4" /></span>
          <span class="font-semibold">{{ KINDS[kind].label }}</span>
          <span class="text-sm text-muted-foreground">{{ KINDS[kind].desc }}</span>
        </button>
        <template v-for="app in [apps[kind]]" :key="app?.package">
          <span v-if="app?.installed" class="mt-auto flex h-8 items-center gap-1.5 text-xs text-muted-foreground">
            <Check class="size-3.5 text-success" /> {{ app.package }} {{ t("terpasang", "installed") }}
          </span>
          <div v-else-if="app" class="relative z-10 mt-auto self-start">
            <Button size="sm" variant="outline" :disabled="!!installing" @click="emit('install', app)">
              <LoaderCircle v-if="installing === kind" class="animate-spin" />
              <Download v-else />
              {{ installing === kind ? t("Memasang", "Installing") : "Install" }} {{ app.package }}
            </Button>
          </div>
        </template>
      </div>
    </div>

    <section v-if="UNAVAILABLE_VPN_KINDS.length" class="mt-6 border-t pt-5" aria-labelledby="unavailable-connection-title">
      <h3 id="unavailable-connection-title" class="font-semibold">{{ t("Belum tersedia di Vanta untuk macOS", "Not available in Vanta on macOS") }}</h3>
      <p class="mt-1 text-sm text-muted-foreground">{{
        t("Vanta belum punya helper macOS dengan izin admin untuk mengelola tunnel ini. Tipe berikut tersedia di Vanta untuk Linux dan Windows.", "Vanta does not yet have a macOS helper with admin privileges to manage these tunnels. These types are available in Vanta on Linux and Windows.")
      }}</p>
      <ul class="mt-3 grid gap-2 sm:grid-cols-2">
        <li v-for="kind in UNAVAILABLE_VPN_KINDS" :key="kind" class="flex flex-wrap items-center justify-between gap-2 rounded-lg border px-3 py-2 text-sm">
          <span class="flex min-w-0 items-center gap-2"><KindIcon :kind="kind" class="size-4 shrink-0 text-muted-foreground" />{{ KINDS[kind].label }}</span>
          <Badge variant="outline" class="text-xs text-muted-foreground">{{ t("Belum didukung", "Not supported") }}</Badge>
        </li>
      </ul>
    </section>
  </section>
</template>
