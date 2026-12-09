<script setup lang="ts">
import { computed } from "vue";
import { Sparkles } from "@lucide/vue";
// Logo brand dari @lobehub/icons-static-svg (MIT); hanya file yang diimpor ikut ke bundle.
import antigravity from "@lobehub/icons-static-svg/icons/antigravity-color.svg?raw";
import claude from "@lobehub/icons-static-svg/icons/claude-color.svg?raw";
import copilot from "@lobehub/icons-static-svg/icons/githubcopilot.svg?raw";
import codex from "@lobehub/icons-static-svg/icons/codex-color.svg?url";
import gemini from "@lobehub/icons-static-svg/icons/geminicli-color.svg?raw";
import goose from "@lobehub/icons-static-svg/icons/goose.svg?raw";
import minimax from "@lobehub/icons-static-svg/icons/minimax-color.svg?raw";
import opencode from "@lobehub/icons-static-svg/icons/opencode.svg?raw";
import pi from "@lobehub/icons-static-svg/icons/pi.svg?raw";
import qoder from "@lobehub/icons-static-svg/icons/qoder-color.svg?raw";
import mistral from "@lobehub/icons-static-svg/icons/mistral-color.svg?raw";
import qwen from "@lobehub/icons-static-svg/icons/qwen-color.svg?raw";
import openai from "@lobehub/icons-static-svg/icons/openai.svg?raw";
import anthropic from "@lobehub/icons-static-svg/icons/anthropic.svg?raw";
import deepseek from "@lobehub/icons-static-svg/icons/deepseek-color.svg?raw";
import zai from "@lobehub/icons-static-svg/icons/zai.svg?raw";
import openrouter from "@lobehub/icons-static-svg/icons/openrouter.svg?raw";
import jcode from "@/assets/jcode.svg?url"; // https://jcode.sh/favicon.svg

const props = defineProps<{ name: string; command: string }>();

// Dicocokkan dengan perintah dulu (lebih pasti), lalu nama profil.
const LOGOS: [RegExp, string][] = [
  [/(?:^|[\s/\\"'])jcode(?:\.exe)?(?=$|[\s"'])/i, jcode],
  [/claude/i, claude],
  [/openai|^gpt-/i, openai],
  [/anthropic/i, anthropic],
  [/deepseek/i, deepseek],
  [/^z\.?ai$|^glm-/i, zai],
  [/openrouter/i, openrouter],
  [/codex/i, codex],
  [/gemini/i, gemini],
  [/qwen/i, qwen],
  [/opencode/i, opencode],
  [/goose/i, goose],
  [/^agy\b|antigravity/i, antigravity],
  [/^mcode\b|minimax/i, minimax],
  [/^pi$|\bpi-acp\b/i, pi],
  [/qoder/i, qoder],
  [/copilot/i, copilot],
  [/^vibe(?:-acp)?$|mistral/i, mistral],
];
const logo = computed(() => {
  const command = props.command.trim();
  const name = props.name.trim();
  const asset = LOGOS.find(([re]) => re.test(command))?.[1] ?? LOGOS.find(([re]) => re.test(name))?.[1];
  // <title> bawaan SVG ikut terbaca sebagai teks (mis. di SelectValue jadi "AntigravityAntigravity").
  return asset === codex || asset === jcode ? asset : asset?.replace(/<title>[\s\S]*?<\/title>/, "");
});
</script>

<template>
  <!-- Gambar terpisah mengisolasi ID gradasi saat beberapa logo Codex tampil bersamaan. -->
  <img v-if="logo === codex || logo === jcode" :src="logo" alt="" class="shrink-0" aria-hidden="true" />
  <!-- Logo satu warna memakai currentColor, jadi ikut warna teks di mode terang/gelap. -->
  <span v-else-if="logo" class="agent-logo grid place-items-center" aria-hidden="true" v-html="logo" />
  <Sparkles v-else aria-hidden="true" />
</template>

<style scoped>
.agent-logo :deep(svg) { width: 100%; height: 100%; }
</style>
