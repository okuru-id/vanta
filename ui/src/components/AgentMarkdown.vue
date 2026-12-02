<script lang="ts">
import MarkdownIt from "markdown-it";

// Teks agent tidak tepercaya: HTML tidak dirender dan gambar (bisa membocorkan data lewat URL-nya) dimatikan.
const md = new MarkdownIt({ html: false, linkify: true, breaks: true }).disable("image");
// Tanpa ini nama file seperti main.rs dan README.md ikut jadi tautan.
md.linkify.set({ fuzzyLink: false, fuzzyEmail: false });
// Tanpa href, supaya klik apa pun (termasuk klik tengah dan menu klik kanan) tidak memindahkan halaman aplikasi.
md.renderer.rules.link_open = (tokens, i) => {
  const url = md.utils.escapeHtml(String(tokens[i].attrGet("href") ?? ""));
  return `<a role="link" tabindex="0" title="${url}" data-url="${url}">`;
};
</script>

<script setup lang="ts">
import { computed } from "vue";
import { invoke } from "@tauri-apps/api/core";

const props = defineProps<{ text: string }>();
const html = computed(() => md.render(props.text));

function openLink(event: Event) {
  const url = (event.target as HTMLElement).closest<HTMLElement>("[data-url]")?.dataset.url;
  if (url) invoke("open_link", { url });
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
.markdown :deep(a) { color: var(--success); cursor: pointer; text-decoration: underline; text-underline-offset: 3px; }
.markdown :deep(code) { padding: 0.1rem 0.35rem; border-radius: 5px; background: var(--secondary); font-size: 0.85em; }
.markdown :deep(pre) { overflow-x: auto; padding: 0.75rem 0.9rem; border: 1px solid var(--border); border-radius: var(--radius); background: var(--muted); font-size: 0.8rem; line-height: 1.55; }
.markdown :deep(pre code) { padding: 0; background: none; font-size: inherit; }
.markdown :deep(blockquote) { padding-left: 0.9rem; border-left: 3px solid var(--border); color: var(--muted-foreground); }
.markdown :deep(table) { display: block; overflow-x: auto; border-collapse: collapse; }
.markdown :deep(:is(th, td)) { padding: 0.35rem 0.7rem; border: 1px solid var(--border); text-align: left; }
.markdown :deep(th) { background: var(--muted); font-weight: 600; }
</style>
