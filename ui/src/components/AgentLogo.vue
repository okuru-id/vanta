<script setup lang="ts">
import { computed } from "vue";
import { Sparkles } from "@lucide/vue";
// Logo brand dari @lobehub/icons-static-svg (MIT); hanya file yang diimpor ikut ke bundle.
import antigravity from "@lobehub/icons-static-svg/icons/antigravity-color.svg?raw";
import claude from "@lobehub/icons-static-svg/icons/claude-color.svg?raw";
import codex from "@lobehub/icons-static-svg/icons/codex-color.svg?raw";
import gemini from "@lobehub/icons-static-svg/icons/geminicli-color.svg?raw";
import goose from "@lobehub/icons-static-svg/icons/goose.svg?raw";
import minimax from "@lobehub/icons-static-svg/icons/minimax-color.svg?raw";
import opencode from "@lobehub/icons-static-svg/icons/opencode.svg?raw";
import pi from "@lobehub/icons-static-svg/icons/pi.svg?raw";
import qoder from "@lobehub/icons-static-svg/icons/qoder-color.svg?raw";
import qwen from "@lobehub/icons-static-svg/icons/qwen-color.svg?raw";

const props = defineProps<{ name: string; command: string }>();

// Dicocokkan dengan perintah dulu (lebih pasti), lalu nama profil.
const LOGOS: [RegExp, string][] = [
  [/claude/i, claude],
  [/codex/i, codex],
  [/gemini/i, gemini],
  [/qwen/i, qwen],
  [/opencode/i, opencode],
  [/goose/i, goose],
  [/^agy\b|antigravity/i, antigravity],
  [/^mcode\b|minimax/i, minimax],
  [/^pi$|\bpi-acp\b/i, pi],
  [/qoder/i, qoder],
];
const svg = computed(() => {
  const command = props.command.trim();
  const name = props.name.trim();
  const svg = LOGOS.find(([re]) => re.test(command))?.[1] ?? LOGOS.find(([re]) => re.test(name))?.[1];
  // <title> bawaan SVG ikut terbaca sebagai teks (mis. di SelectValue jadi "AntigravityAntigravity").
  return svg?.replace(/<title>[\s\S]*?<\/title>/, "");
});
</script>

<template>
  <!-- Logo satu warna memakai currentColor, jadi ikut warna teks di mode terang/gelap. -->
  <span v-if="svg" class="agent-logo grid place-items-center" aria-hidden="true" v-html="svg" />
  <Sparkles v-else aria-hidden="true" />
</template>

<style scoped>
.agent-logo :deep(svg) { width: 100%; height: 100%; }
</style>
