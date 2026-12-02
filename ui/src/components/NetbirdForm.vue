<script setup lang="ts">
import { Field, FieldDescription, FieldGroup, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Check, ChevronDown } from "@lucide/vue";
import Advanced from "@/components/Advanced.vue";
import PasswordInput from "@/components/PasswordInput.vue";
import { t } from "@/lib/i18n";
import type { NbProfile } from "@/types";

const p = defineModel<NbProfile>({ required: true });
const secret = defineModel<string>("secret", { default: "" });
defineProps<{ profiles: string[] }>();
</script>

<template>
  <FieldGroup>
    <div class="grid gap-4 sm:grid-cols-2">
      <Field>
        <FieldLabel for="n-url">Management URL</FieldLabel>
        <Input id="n-url" v-model="p.management_url" placeholder="https://api.netbird.io:443" spellcheck="false" />
        <FieldDescription class="text-xs">{{ t("Ganti untuk server NetBird sendiri.", "Change this for a self-hosted server.") }}</FieldDescription>
      </Field>
      <Field>
        <FieldLabel for="n-profile">{{ t("Profil NetBird", "NetBird profile") }}</FieldLabel>
        <!-- Bebas diketik (nama baru = profil baru), atau pilih profil yang sudah ada. -->
        <div class="flex gap-1.5">
          <Input id="n-profile" v-model="p.nb_profile" spellcheck="false" />
          <DropdownMenu v-if="profiles.length">
            <DropdownMenuTrigger as-child>
              <Button variant="outline" size="icon" :aria-label="t('Pilih profil', 'Choose profile')"><ChevronDown /></Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" class="min-w-48">
              <DropdownMenuItem v-for="name in profiles" :key="name" @select="p.nb_profile = name">
                {{ name }}
                <Check v-if="p.nb_profile === name" class="ml-auto text-success" />
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
        <FieldDescription class="text-xs">
          {{
            t(
              "Satu profil = satu akun. Pakai nama lain untuk akun lain; profil baru dibuat saat Connect.",
              "One profile = one account. Use another name for another account; new profiles are created on Connect.",
            )
          }}
        </FieldDescription>
      </Field>
    </div>
    <Advanced>
      <div class="grid gap-4 sm:grid-cols-2">
        <Field>
          <FieldLabel for="n-host">{{ t("Hostname perangkat", "Device hostname") }}</FieldLabel>
          <Input id="n-host" v-model="p.hostname" spellcheck="false" />
        </Field>
        <Field>
          <FieldLabel for="n-key">{{ t("Setup key (opsional)", "Setup key (optional)") }}</FieldLabel>
          <PasswordInput id="n-key" v-model="secret" autocomplete="new-password" />
          <FieldDescription class="text-xs">{{ t("Kosong = login lewat browser.", "Empty = log in through the browser.") }}</FieldDescription>
        </Field>
      </div>
    </Advanced>
  </FieldGroup>
</template>
