<script lang="ts">
import MarkdownIt from "markdown-it";

// Teks agent tidak tepercaya: HTML tidak dirender dan gambar (bisa membocorkan data lewat URL-nya) dimatikan.
const md = new MarkdownIt({ html: false, linkify: true, breaks: true }).disable("image");
// Tanpa ini nama file seperti main.rs dan README.md ikut jadi tautan.
md.linkify.set({ fuzzyLink: false, fuzzyEmail: false });
// Tanpa href, supaya klik apa pun (termasuk klik tengah dan menu klik kanan) tidak memindahkan halaman aplikasi.
md.renderer.rules.link_open = (tokens, i) => {
  const url = md.utils.escapeHtml(String(tokens[i].attrGet("href") ?? ""));
  return `<a role="link" tabindex="0" data-url="${url}">`;
};
// Sisakan tempat untuk tombol Vue di setiap blok kode.
for (const rule of ["fence", "code_block"] as const) {
  const render = md.renderer.rules[rule]!;
  md.renderer.rules[rule] = (...args) => `<div class="code-block">${render(...args)}<button data-copy></button></div>`;
}
</script>

<script setup lang="ts">
import { computed, h, type VNodeChild } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { Check, Copy } from "@lucide/vue";
import AppTooltip from "@/components/AppTooltip.vue";
import { Button } from "@/components/ui/button";
import { t } from "@/lib/i18n";

const props = defineProps<{ text: string }>();
const nodes = computed(() => {
  const template = document.createElement("template");
  template.innerHTML = md.render(props.text);
  return Array.from(template.content.childNodes, renderNode);
});
const MarkdownContent = () => nodes.value;

function renderNode(node: Node): VNodeChild {
  if (node instanceof Text) return node.data;
  if (!(node instanceof HTMLElement)) return null;

  if (node.hasAttribute("data-copy")) {
    const label = t("Salin", "Copy");
    return h(AppTooltip, { text: label }, () => h(Button, {
      type: "button", variant: "ghost", size: "icon-xs", "aria-label": label, "data-copy": "",
    }, () => [h(Copy), h(Check)]));
  }

  const children = Array.from(node.childNodes, renderNode);
  const url = node.dataset.url;
  if (node.localName === "a" && url !== undefined) {
    return h(AppTooltip, { text: url }, () => h("a", { role: "link", tabindex: 0, "data-url": url }, children));
  }

  const attrs: Record<string, string> = {};
  for (const name of ["class", "start", "style"]) {
    const value = node.getAttribute(name);
    if (value !== null) attrs[name] = value;
  }
  return h(node.localName, attrs, children);
}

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
  <div class="markdown text-sm leading-relaxed break-words" @click="openLink" @keydown.enter="openLink">
    <MarkdownContent />
  </div>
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
