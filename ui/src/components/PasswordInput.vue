<script setup lang="ts">
import AppTooltip from "@/components/AppTooltip.vue";
import { ref } from "vue";
import { Eye, EyeOff } from "@lucide/vue";
import { Input } from "@/components/ui/input";
import { t } from "@/lib/i18n";

const model = defineModel<string>({ default: "" });

defineProps<{
  id?: string;
  placeholder?: string;
  autocomplete?: string;
}>();

const visible = ref(false);
</script>

<template>
  <div class="relative">
    <Input
      :id="id"
      v-model="model"
      :type="visible ? 'text' : 'password'"
      :placeholder="placeholder"
      :autocomplete="autocomplete"
      class="pr-10"
    />
    <AppTooltip :text="visible ? t('Sembunyikan password', 'Hide password') : t('Tampilkan password', 'Show password')">
      <button
        type="button"
        class="absolute inset-y-0 right-0 flex w-10 items-center justify-center rounded-r-md text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-none"
        :aria-label="visible ? t('Sembunyikan password', 'Hide password') : t('Tampilkan password', 'Show password')"
        @click="visible = !visible"
      >
        <EyeOff v-if="visible" class="size-4" />
        <Eye v-else class="size-4" />
      </button>
    </AppTooltip>
  </div>
</template>
