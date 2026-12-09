<script lang="ts">
import MarkdownIt from "markdown-it";
import { buttonVariants } from "@/components/ui/button";
import { t } from "@/lib/i18n";

// Teks agent tidak tepercaya: HTML tidak dirender dan gambar (bisa membocorkan data lewat URL-nya) dimatikan.
const md = new MarkdownIt({ html: false, linkify: true, breaks: true }).disable("image");
// Tanpa ini nama file seperti main.rs dan README.md ikut jadi tautan.
md.linkify.set({ fuzzyLink: false, fuzzyEmail: false });
// Tanpa href, supaya klik apa pun (termasuk klik tengah dan menu klik kanan) tidak memindahkan halaman aplikasi.
md.renderer.rules.link_open = (tokens, i) => {
  const url = md.utils.escapeHtml(String(tokens[i].attrGet("href") ?? ""));
  return `<a role="link" tabindex="0" title="${url}" data-url="${url}">`;
};
// Blok kode (perintah) diberi tombol salin; ikon Copy/Check dari lucide.
const svg = (d: string) => `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const copyIcon = svg('<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>');
const checkIcon = svg('<path d="M20 6 9 17l-5-5"/>');
for (const rule of ["fence", "code_block"] as const) {
  const render = md.renderer.rules[rule]!;
  md.renderer.rules[rule] = (...args) => {
    const label = t("Salin", "Copy");
    return `<div class="code-block">${render(...args)}<button type="button" data-copy class="${buttonVariants({ variant: "ghost", size: "icon-xs" })}" aria-label="${label}" title="${label}">${copyIcon}${checkIcon}</button></div>`;
  };
}
</script>

<script setup lang="ts">
import { computed } from "vue";
import { invoke } from "@tauri-apps/api/core";

const props = defineProps<{ text: string }>();
const html = computed(() => md.render(props.text));

async function copyCode(button: HTMLElement) {
  const code = button.parentElement?.querySelector("pre")?.textContent ?? "";
  await navigator.clipboard.writeText(code.replace(/\n$/, "")).catch(() => {});
  button.dataset.copied = "";
  setTimeout(() => delete button.dataset.copied, 1500);
}

function openLink(event: Event) {
  const target = event.target as HTMLElement;
  const copy = target.closest<HTMLElement>("[data-copy]");
  if (copy) return copyCode(copy);
  const link = target.closest<HTMLElement>("a[data-url]");
  if (link) {
    const url = link.dataset.url;
    if (url) invoke("open_link", { url });
  }
}
</script>

<template>
  <div class="markdown text-sm leading-relaxed break-words" @click="openLink" @keydown.enter="openLink" v-html="html" />
</template>

<style scoped>
.markdown :deep(> * + *) { margin-top: 0.75rem; }
.markdown :deep(:is(h1, h2, h3, h4)) { font-weight: 700; line-height: 1.35; }
.markdown :deep(h1) { font-size: 1.2rem; }
.markdown :deep(h2) { font-size: 1.1rem; }
.markdown :deep(h3) { font-size: 1rem; }
.markdown :deep(:is(ul, ol)) { padding-left: 1.35rem; }
.markdown :deep(ul) { list-style: disc; }
.markdown :deep(ol) { list-style: decimal; }
.markdown :deep(li + li), .markdown :deep(li > :is(ul, ol)) { margin-top: 0.25rem; }
.markdown :deep(li::marker) { color: var(--label); }
.markdown :deep(a) { color: var(--success); cursor: pointer; text-decoration: underline; text-underline-offset: 3px; pointer-events: auto; }
.markdown :deep(code) { padding: 0.1rem 0.35rem; border-radius: 5px; background: var(--secondary); font-size: 0.85em; }
.markdown :deep(pre) { overflow-x: auto; padding: 0.75rem 0.9rem; border: 1px solid var(--border); border-radius: var(--radius); background: var(--muted); font-size: 0.8rem; line-height: 1.55; }
.markdown :deep(.code-block) { position: relative; }
.markdown :deep(.code-block > button) { position: absolute; top: 0.4rem; right: 0.4rem; color: var(--muted-foreground); background: var(--muted); opacity: 0; }
.markdown :deep(.code-block:hover > button), .markdown :deep(.code-block > button:focus-visible) { opacity: 1; }
.markdown :deep(.code-block > button > svg:last-child), .markdown :deep(.code-block > button[data-copied] > svg:first-child) { display: none; }
.markdown :deep(.code-block > button[data-copied] > svg:last-child) { display: block; color: var(--success); }
.markdown :deep(pre code) { padding: 0; background: none; font-size: inherit; }
.markdown :deep(blockquote) { padding-left: 0.9rem; border-left: 3px solid var(--border); color: var(--muted-foreground); }
.markdown :deep(table) { display: block; overflow-x: auto; border-collapse: collapse; }
.markdown :deep(:is(th, td)) { padding: 0.35rem 0.7rem; border: 1px solid var(--border); text-align: left; }
.markdown :deep(th) { background: var(--muted); font-weight: 600; }
</style>
