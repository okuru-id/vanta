<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { computed, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { toast } from "vue-sonner";
import { Download, ExternalLink, FolderOpen, LoaderCircle, RefreshCw, Trash2 } from "@lucide/vue";
import SettingRow from "@/components/SettingRow.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectSeparator, SelectTrigger, SelectValue } from "@/components/ui/select";
import { t } from "@/lib/i18n";
import { CODEX_PETS_URL, forgetSheet, loadPets, pets, type PetInfo } from "@/lib/pets";

/** Id pet Codex yang dipakai; "" = kucing bawaan Vanta. */
const model = defineModel<string>({ required: true });
const CAT = "cat";
const busy = ref(false);
/** Nama pet codex-pets.net / petscodex.com, tautannya, atau perintah npx-nya. */
const name = ref("");
const installing = ref(false);
const selected = computed(() => pets.value.find((p) => p.id === model.value));

onMounted(loadPets);

async function importPet() {
  const path = await open({
    title: t("Impor pet Codex", "Import a Codex pet"),
    filters: [{ name: t("Pet Codex (zip atau pet.json)", "Codex pet (zip or pet.json)"), extensions: ["zip", "json"] }],
  });
  if (typeof path !== "string") return;
  busy.value = true;
  try {
    const pet = await invoke<PetInfo>("pet_import", { path });
    forgetSheet(pet.id);
    await loadPets();
    model.value = pet.id;
    toast.success(t(`Pet ${pet.name} dipasang`, `${pet.name} is now your pet`));
  } catch (e) {
    toast.error(t("Pet tidak bisa diimpor", "The pet could not be imported"), { description: String(e) });
  } finally {
    busy.value = false;
  }
}

async function installPet() {
  if (!name.value.trim() || installing.value) return;
  installing.value = true;
  try {
    const pet = await invoke<PetInfo>("pet_install", { name: name.value });
    forgetSheet(pet.id);
    await loadPets();
    model.value = pet.id;
    name.value = "";
    toast.success(t(`Pet ${pet.name} dipasang`, `${pet.name} is now your pet`), {
      description: t("Disimpan di ~/.codex/pets, jadi Codex juga bisa memakainya.", "Saved in ~/.codex/pets, so Codex can use it too."),
    });
  } catch (e) {
    toast.error(t("Pet tidak bisa dipasang", "The pet could not be installed"), { description: String(e) });
  } finally {
    installing.value = false;
  }
}

async function removePet(pet: PetInfo) {
  try {
    await invoke("pet_remove", { id: pet.id });
    forgetSheet(pet.id);
    if (model.value === pet.id) model.value = "";
    await loadPets();
    toast(t(`${pet.name} dihapus dari Vanta`, `${pet.name} removed from Vanta`));
  } catch (e) {
    toast.error(String(e));
  }
}
</script>

<template>
  <SettingRow
    id="pref-pet-skin"
    :label="t('Karakter pet', 'Pet character')"
    :description="t('Kucing bawaan Vanta, atau pet Codex dari codex-pets.net / petscodex.com: ketik namanya (atau tempel tautan / perintah npx), atau impor zip yang diunduh. Pet di ~/.codex/pets muncul otomatis.', 'The built-in Vanta cat, or a Codex pet from codex-pets.net / petscodex.com: type its name (or paste its link or npx command), or import a downloaded zip. Pets in ~/.codex/pets show up automatically.')"
  >
    <div class="grid gap-2">
      <Select :model-value="model || CAT" @update:model-value="(v) => (model = v === CAT ? '' : String(v))" @update:open="(o) => o && loadPets()">
        <SelectTrigger id="pref-pet-skin" class="w-full"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem :value="CAT">{{ t("Kucing Vanta (bawaan)", "Vanta cat (built-in)") }}</SelectItem>
          <template v-if="pets.length">
            <SelectSeparator />
            <SelectItem v-for="pet in pets" :key="pet.id" :value="pet.id">
              {{ pet.name }}
            </SelectItem>
          </template>
          <!-- Pet yang dipilih tapi sudah tidak ada tetap punya label. -->
          <SelectItem v-if="model && !selected" :value="model">{{ t("Pet tidak ditemukan", "Pet not found") }}</SelectItem>
        </SelectContent>
      </Select>
      <p v-if="selected" class="text-xs text-muted-foreground">
        {{ selected.removable ? t("Diimpor ke Vanta", "Imported into Vanta") : t("Dari ~/.codex/pets", "From ~/.codex/pets") }}<template v-if="selected.description"> · {{ selected.description }}</template>
      </p>
      <form class="flex gap-2" @submit.prevent="installPet">
        <Input
          v-model="name"
          class="h-8 min-w-0 flex-1"
          spellcheck="false"
          :placeholder="t('Nama pet atau tautan petscodex.com, mis. holo', 'Pet name or petscodex.com link, e.g. holo')"
          :aria-label="t('Nama pet', 'Pet name')"
        />
        <Button type="submit" size="sm" :disabled="!name.trim() || installing">
          <LoaderCircle v-if="installing" class="animate-spin" /><Download v-else />{{ t("Pasang", "Install") }}
        </Button>
      </form>
      <div class="flex flex-wrap gap-2">
        <Button variant="outline" size="sm" :disabled="busy" @click="importPet">
          <LoaderCircle v-if="busy" class="animate-spin" /><FolderOpen v-else />{{ t("Impor pet…", "Import pet…") }}
        </Button>
        <Button variant="outline" size="sm" @click="invoke('open_link', { url: CODEX_PETS_URL })">
          <ExternalLink />codex-pets.net
        </Button>
        <AppTooltip :text="t('Muat ulang daftar pet', 'Reload the pet list')">
          <Button variant="ghost" size="sm" :aria-label="t('Muat ulang daftar pet', 'Reload the pet list')" @click="loadPets">
            <RefreshCw />
          </Button>
        </AppTooltip>
        <Button v-if="selected?.removable" variant="ghost" size="sm" class="text-destructive hover:text-destructive" @click="removePet(selected)">
          <Trash2 />{{ t("Hapus", "Remove") }}
        </Button>
      </div>
    </div>
  </SettingRow>
</template>
