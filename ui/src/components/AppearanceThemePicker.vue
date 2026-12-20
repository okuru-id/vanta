<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Check, Monitor, Moon, Palette, RotateCcw, Sun } from "@lucide/vue";
import AnimatedTabsList from "@/components/AnimatedTabsList.vue";
import SettingRow from "@/components/SettingRow.vue";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLabel, FieldSeparator } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Tabs, TabsTrigger } from "@/components/ui/tabs";
import { t } from "@/lib/i18n";
import {
  ACCENTS,
  BACKGROUNDS,
  CUSTOM_ACCENT_SWATCHES,
  THEME_PRESETS,
  accent,
  accentSwatchColor,
  activePreset,
  applyThemePreset,
  background,
  backgroundLabel,
  isCustomAccent,
  isDark,
  mode,
  normalizeHexColor,
  setAccent,
  setBackground,
  setMode,
  type AccentName,
  type Background,
  type Mode,
  type SurfaceTokens,
  type ThemePreset,
} from "@/lib/theme";

type BackgroundFilter = "all" | "classic" | "editor";

const bgFilter = ref<BackgroundFilter>("all");
const customOpen = ref(false);
const hexInput = ref(isCustomAccent.value ? accent.value : "#3b82f6");

watch(accent, (value) => {
  if (!Object.prototype.hasOwnProperty.call(ACCENTS, value)) {
    hexInput.value = value;
  }
});

const parsedHex = computed(() => normalizeHexColor(hexInput.value));
const isDefaultTheme = computed(() => background.value === "navy" && accent.value === "blue");

const activePresetLabel = computed(() => {
  const found = THEME_PRESETS.find((p) => p.id === activePreset.value);
  return found ? t(found.label[0], found.label[1]) : t("Kustom", "Custom");
});

const accentEntries = Object.entries(ACCENTS) as [AccentName, (typeof ACCENTS)[AccentName]][];
const backgroundEntries = computed(() => {
  const all = Object.entries(BACKGROUNDS) as [Background, (typeof BACKGROUNDS)[Background]][];
  if (bgFilter.value === "all") return all;
  return all.filter(([, def]) => def.group === bgFilter.value);
});

function presetPreview(preset: ThemePreset) {
  const surface: SurfaceTokens = isDark.value ? BACKGROUNDS[preset.background].dark : BACKGROUNDS[preset.background].light;
  const accentDef = isDark.value ? ACCENTS[preset.accent].dark : ACCENTS[preset.accent].light;
  const fg = surface.foreground ?? (isDark.value ? "#e7ecf6" : "#0f1a2b");
  const mutedFg = surface.mutedForeground ?? (isDark.value ? "#a6b2cd" : "#5d6f86");
  return {
    bg: surface.background,
    card: surface.card,
    sidebar: surface.sidebar,
    border: surface.border,
    fg,
    mutedFg,
    primary: accentDef.primary,
    accentSoft: accentDef.accent,
  };
}

function bgSwatch(key: Background) {
  const surface = isDark.value ? BACKGROUNDS[key].dark : BACKGROUNDS[key].light;
  return [surface.sidebar, surface.background, surface.card] as const;
}

function applyCustomHex() {
  if (!parsedHex.value) return;
  setAccent(parsedHex.value);
  customOpen.value = false;
}

function pickQuickSwatch(hex: `#${string}`) {
  hexInput.value = hex;
  setAccent(hex);
}

function resetAppearanceColors() {
  applyThemePreset("vanta");
}
</script>

<template>
  <SettingRow
    id="pref-mode"
    :label="t('Mode', 'Mode')"
    :description="t('Sistem mengikuti pengaturan terang/gelap komputer.', 'System follows the computer light/dark setting.')"
  >
    <Tabs :model-value="mode" @update:model-value="(v) => setMode(v as Mode)">
      <AnimatedTabsList id="pref-mode" class="w-full">
        <TabsTrigger value="light"><Sun />{{ t("Terang", "Light") }}</TabsTrigger>
        <TabsTrigger value="dark"><Moon />{{ t("Gelap", "Dark") }}</TabsTrigger>
        <TabsTrigger value="system"><Monitor />{{ t("Sistem", "System") }}</TabsTrigger>
      </AnimatedTabsList>
    </Tabs>
  </SettingRow>

  <FieldSeparator />

  <!-- Preset tema terkurasi -->
  <div id="pref-presets" class="grid gap-3">
    <div class="flex flex-wrap items-start justify-between gap-2">
      <div class="grid gap-1">
        <FieldLabel for="pref-presets">{{ t("Preset tema", "Theme presets") }}</FieldLabel>
        <FieldDescription class="text-xs">
          {{ t("Paduan latar dan warna aksen siap pakai. Setiap tema mendukung mode terang dan gelap.", "Ready-made background and accent pairings. Every theme supports both light and dark modes.") }}
        </FieldDescription>
      </div>
      <div class="flex items-center gap-1.5">
        <Badge variant="secondary" class="font-normal">{{ activePresetLabel }}</Badge>
        <Button
          v-if="!isDefaultTheme"
          type="button"
          variant="ghost"
          size="xs"
          @click="resetAppearanceColors"
        >
          <RotateCcw class="size-3.5" />{{ t("Bawaan", "Default") }}
        </Button>
      </div>
    </div>

    <div class="grid grid-cols-2 gap-2.5 sm:grid-cols-3 lg:grid-cols-4">
      <Button
        v-for="preset in THEME_PRESETS"
        :key="preset.id"
        type="button"
        variant="outline"
        class="h-auto flex-col items-stretch gap-2 rounded-xl p-2 text-left font-normal transition-colors"
        :aria-pressed="activePreset === preset.id"
        :class="activePreset === preset.id && 'border-primary ring-2 ring-primary/35'"
        @click="applyThemePreset(preset.id)"
      >
        <div
          class="flex h-12 overflow-hidden rounded-lg border"
          :style="{
            background: presetPreview(preset).bg,
            borderColor: presetPreview(preset).border,
          }"
          aria-hidden="true"
        >
          <div
            class="flex w-1/4 flex-col gap-1 border-r p-1.5"
            :style="{
              background: presetPreview(preset).sidebar,
              borderColor: presetPreview(preset).border,
            }"
          >
            <span class="h-1.5 w-full rounded-full" :style="{ background: presetPreview(preset).primary }" />
            <span class="h-1 w-4/5 rounded-full opacity-40" :style="{ background: presetPreview(preset).mutedFg }" />
            <span class="h-1 w-3/5 rounded-full opacity-30" :style="{ background: presetPreview(preset).mutedFg }" />
          </div>
          <div class="flex flex-1 flex-col justify-between p-1.5">
            <div
              class="flex items-center justify-between gap-1 rounded border px-1.5 py-1"
              :style="{
                background: presetPreview(preset).card,
                borderColor: presetPreview(preset).border,
              }"
            >
              <span class="h-1.5 w-1/2 rounded-full opacity-75" :style="{ background: presetPreview(preset).fg }" />
              <span class="h-2 w-4 rounded-full" :style="{ background: presetPreview(preset).primary }" />
            </div>
            <div class="flex items-center gap-1">
              <span class="h-1.5 w-5 rounded-full" :style="{ background: presetPreview(preset).accentSoft }" />
              <span class="h-1 w-1/3 rounded-full opacity-35" :style="{ background: presetPreview(preset).mutedFg }" />
            </div>
          </div>
        </div>
        <div class="flex items-center justify-between gap-1.5 px-0.5">
          <span class="truncate text-xs font-medium text-foreground">{{ t(preset.label[0], preset.label[1]) }}</span>
          <span
            v-if="activePreset === preset.id"
            class="grid size-4 shrink-0 place-items-center rounded-full bg-primary text-primary-foreground"
          >
            <Check class="size-2.5" />
          </span>
          <span
            v-else
            class="size-2.5 shrink-0 rounded-full ring-1 ring-black/15 dark:ring-white/20"
            :style="{ background: presetPreview(preset).primary }"
          />
        </div>
      </Button>
    </div>
  </div>

  <FieldSeparator />

  <!-- Warna aksen -->
  <div id="pref-accent" class="grid gap-3">
    <div class="grid gap-1">
      <FieldLabel for="pref-accent">{{ t("Warna aksen", "Accent color") }}</FieldLabel>
      <FieldDescription class="text-xs">
        {{ t("Warna utama untuk tombol, menu aktif, tautan, dan sorotan. Bisa dipadukan bebas dengan latar mana pun.", "Primary color for buttons, active menu, links, and highlights. Mix freely with any background.") }}
      </FieldDescription>
    </div>

    <div class="flex flex-wrap gap-1.5">
      <Button
        v-for="[key, def] in accentEntries"
        :key="key"
        type="button"
        variant="outline"
        size="sm"
        class="gap-1.5"
        :aria-pressed="accent === key"
        :class="accent === key && 'border-primary ring-2 ring-primary/35'"
        @click="setAccent(key)"
      >
        <span
          class="size-3 shrink-0 rounded-full ring-1 ring-black/15 dark:ring-white/20"
          :style="{ background: accentSwatchColor(key, isDark) }"
        />
        {{ t(def.label[0], def.label[1]) }}
      </Button>

      <Popover v-model:open="customOpen">
        <PopoverTrigger as-child>
          <Button
            type="button"
            variant="outline"
            size="sm"
            class="gap-1.5"
            :aria-pressed="isCustomAccent"
            :class="isCustomAccent && 'border-primary ring-2 ring-primary/35'"
          >
            <span
              v-if="isCustomAccent"
              class="size-3 shrink-0 rounded-full ring-1 ring-black/15 dark:ring-white/20"
              :style="{ background: accent }"
            />
            <Palette v-else class="size-3.5 opacity-75" />
            {{ isCustomAccent ? accent.toUpperCase() : t("Kustom", "Custom") }}
          </Button>
        </PopoverTrigger>
        <PopoverContent align="start" class="w-72 p-3">
          <div class="grid gap-3">
            <div class="grid gap-0.5">
              <p class="text-sm font-medium">{{ t("Warna aksen kustom", "Custom accent color") }}</p>
              <p class="text-xs text-muted-foreground">
                {{ t("Pilih warna cepat atau masukkan kode hex (#RRGGBB).", "Pick a quick shade or enter a hex code (#RRGGBB).") }}
              </p>
            </div>
            <div class="grid grid-cols-10 gap-1.5">
              <Button
                v-for="swatch in CUSTOM_ACCENT_SWATCHES"
                :key="swatch"
                type="button"
                variant="ghost"
                size="icon-xs"
                class="size-5 rounded-full p-0 ring-1 ring-black/15 transition-transform hover:scale-110 dark:ring-white/20"
                :class="accent === swatch && 'ring-2 ring-primary ring-offset-2 ring-offset-popover'"
                :style="{ background: swatch }"
                :aria-label="swatch"
                :aria-pressed="accent === swatch"
                @click="pickQuickSwatch(swatch)"
              />
            </div>
            <form class="flex items-center gap-2" @submit.prevent="applyCustomHex">
              <span
                class="size-7 shrink-0 rounded-md border"
                :style="{ background: parsedHex ?? 'transparent' }"
                aria-hidden="true"
              />
              <Input
                v-model="hexInput"
                class="h-8 font-mono text-xs uppercase"
                spellcheck="false"
                maxlength="7"
                placeholder="#3B82F6"
                :aria-label="t('Kode warna hex', 'Hex color code')"
              />
              <Button type="submit" size="sm" class="h-8 px-2.5" :disabled="!parsedHex">
                {{ t("Pakai", "Apply") }}
              </Button>
            </form>
            <p v-if="hexInput.trim() && !parsedHex" class="text-xs text-destructive">
              {{ t("Format hex tidak valid, contoh: #3B82F6", "Invalid hex format, e.g. #3B82F6") }}
            </p>
          </div>
        </PopoverContent>
      </Popover>
    </div>
  </div>

  <FieldSeparator />

  <!-- Warna latar & permukaan -->
  <div id="pref-bg" class="grid gap-3">
    <div class="flex flex-wrap items-start justify-between gap-2">
      <div class="grid gap-1">
        <FieldLabel for="pref-bg">{{ t("Latar", "Background") }}</FieldLabel>
        <FieldDescription class="text-xs">
          {{ t("Warna latar, kartu, dan sidebar. Tiap pilihan punya versi terang dan gelap.", "Background, card, and sidebar colors. Each option has a light and dark version.") }}
        </FieldDescription>
      </div>
      <Tabs v-model="bgFilter">
        <AnimatedTabsList class="h-8">
          <TabsTrigger value="all" class="px-2.5 text-xs">{{ t("Semua", "All") }}</TabsTrigger>
          <TabsTrigger value="classic" class="px-2.5 text-xs">{{ t("Klasik", "Classic") }}</TabsTrigger>
          <TabsTrigger value="editor" class="px-2.5 text-xs">{{ t("Editor", "Editor") }}</TabsTrigger>
        </AnimatedTabsList>
      </Tabs>
    </div>

    <div class="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-4">
      <Button
        v-for="[key] in backgroundEntries"
        :key="key"
        type="button"
        variant="outline"
        size="sm"
        class="justify-start gap-2"
        :aria-pressed="background === key"
        :class="background === key && 'border-primary ring-2 ring-primary/35'"
        @click="setBackground(key)"
      >
        <span class="flex size-4 shrink-0 overflow-hidden rounded-full border">
          <span class="flex-1" :style="{ background: bgSwatch(key)[0] }" />
          <span class="flex-1" :style="{ background: bgSwatch(key)[1] }" />
          <span class="flex-1" :style="{ background: bgSwatch(key)[2] }" />
        </span>
        <span class="min-w-0 flex-1 truncate text-left">{{ t(...backgroundLabel(key, isDark)) }}</span>
        <Check v-if="background === key" class="size-3.5 shrink-0 text-primary" />
      </Button>
    </div>
  </div>
</template>
