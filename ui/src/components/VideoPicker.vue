<script setup lang="ts">
// Isian ID yang berubah menjadi daftar pilihan setelah daftarnya dimuat dari layanan.
import { computed, ref } from "vue";
import { LoaderCircle, RefreshCw } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { t } from "@/lib/i18n";

type Option = { id: string; name: string };
const model = defineModel<string>({ required: true });
const props = defineProps<{ id: string; label: string; placeholder?: string; load: () => Promise<Option[]> }>();
const options = ref<Option[]>([]);
const loading = ref(false);
const error = ref("");
const shown = computed(() => !model.value || options.value.some(o => o.id === model.value)
  ? options.value : [{ id: model.value, name: model.value }, ...options.value]);
async function refresh() {
  loading.value = true;
  error.value = "";
  try {
    options.value = await props.load();
    if (!options.value.length) error.value = t("Daftarnya kosong.", "The list is empty.");
  } catch (e) {
    error.value = String(e);
  }
  loading.value = false;
}
</script>

<template>
  <Field class="gap-1.5">
    <FieldLabel :for="id">{{ label }}</FieldLabel>
    <div class="flex min-w-0 gap-2">
      <Select v-if="options.length" v-model="model">
        <SelectTrigger :id="id" class="min-w-0 flex-1"><SelectValue :placeholder="t('Pilih', 'Choose')" /></SelectTrigger>
        <SelectContent class="max-w-[min(28rem,var(--reka-select-content-available-width))] wrap-anywhere">
          <SelectItem v-for="o in shown" :key="o.id" :value="o.id">{{ o.name }}</SelectItem>
        </SelectContent>
      </Select>
      <Input v-else :id="id" v-model.trim="model" class="min-w-0 flex-1" :placeholder="placeholder" autocomplete="off" spellcheck="false" />
      <AppTooltip :text="t('Muat daftar', 'Load the list')">
        <Button type="button" variant="outline" size="icon" :disabled="loading" :aria-label="t('Muat daftar', 'Load the list') + ': ' + label" @click="refresh">
          <LoaderCircle v-if="loading" class="animate-spin" /><RefreshCw v-else />
        </Button>
      </AppTooltip>
    </div>
    <p v-if="error" role="alert" class="text-xs text-destructive">{{ error }}</p>
  </Field>
</template>
