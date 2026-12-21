<script setup lang="ts">
import { onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { TooltipProvider } from "@/components/ui/tooltip";
import AppTooltip from "./AppTooltip.vue";
import WindowControls from "./WindowControls.vue";
import { initWindowTheme } from "@/lib/windowTheme";
import { isMac } from "@/lib/os";
import { lang, t } from "@/lib/i18n";
import AgentBrowser, { type BrowserTabs, type BrowserPick } from "./AgentBrowser.vue";

const props = defineProps<{ language: "id" | "en" }>();
lang.value = props.language;
initWindowTheme();
const host = getCurrentWindow();
const proxy = host.label.startsWith("proxy-browser-");
const tabs = ref<BrowserTabs>();
const browser = ref<InstanceType<typeof AgentBrowser>>();
const error = ref("");
const topBarControls = [
  "button", "input", "label", "textarea", "select", "a[href]", "summary",
  "[role=button]", "[role=link]", "[role=menuitem]", "[role=tab]", "[role=combobox]",
  "[contenteditable]:not([contenteditable=false])", "[tabindex]",
  "[data-window-controls]", "[data-window-no-drag]",
].join(",");

function moveWindow(event: MouseEvent) {
  if (event.defaultPrevented || event.button !== 0 || event.buttons !== 1
    || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
  const target = event.target;
  const header = event.currentTarget;
  if (!(target instanceof Element) || !(header instanceof HTMLElement)) return;
  const control = target.closest(topBarControls);
  if (control && header.contains(control)) return;
  if (event.detail > 2) return;
  event.preventDefault();
  const action = event.detail === 2 ? host.toggleMaximize() : host.startDragging();
  void action.catch(err => console.warn("Browser window action failed:", err));
}

function sync(update: { tabs?: BrowserTabs; pick?: BrowserPick; ready?: boolean }) {
  if (!proxy) return emitTo("main", "browser-window-update", { label: host.label, ...update });
}

onMounted(async () => {
  try {
    if (!proxy) {
      await listen<{ id: number; name: string; args: Record<string, unknown> | null }>("detached-browser-tool", async ({ payload }) => {
        const reply = (ok: boolean, result: unknown) => invoke("browser_tool_result", { id: payload.id, ok, result: result ?? null });
        try {
          await reply(true, await browser.value!.exec(payload.name, payload.args ?? {}));
        } catch (e) {
          await reply(false, String(e));
        }
      });
    }
    tabs.value = await invoke<BrowserTabs>("browser_window_tabs");
  } catch (e) {
    error.value = String(e);
  }
});
</script>

<template>
  <TooltipProvider :delay-duration="350">
    <div class="flex h-screen flex-col overflow-hidden bg-sidebar">
      <header class="flex h-11 shrink-0 items-center gap-1.5 border-b px-3 select-none" @mousedown="moveWindow">
        <WindowControls :mac="isMac" :class="{ 'order-last': !isMac }" :close-label="t('Tutup browser', 'Close browser')" />
        <AppTooltip :text="`${t('Browser Vanta', 'Vanta Browser')} · ${proxy ? 'Proxy Exit' : 'Agent'}`" side="bottom">
          <div class="flex shrink-0 items-center *:pointer-events-none">
            <img src="/favicon.svg" :alt="`${t('Browser Vanta', 'Vanta Browser')} (${proxy ? 'Proxy Exit' : 'Agent'})`" class="size-5" />
          </div>
        </AppTooltip>
        <div id="browser-titlebar" class="flex h-full min-w-0 flex-1 items-center" />
      </header>
      <p v-if="error" role="alert" class="p-4 text-destructive">{{ error }}</p>
      <AgentBrowser v-if="tabs" ref="browser" v-model="tabs" class="min-h-0 flex-1" visible standalone :proxy="proxy"
        @vue:mounted="sync({ ready: true })" @update:model-value="sync({ tabs: $event })"
        @pick="sync({ pick: $event })" @close="host.close()" />
    </div>
  </TooltipProvider>
</template>
