import type { Component } from "vue";
import { ClipboardPaste, Copy, Scissors, TextSelect } from "@lucide/vue";
import { invoke } from "@tauri-apps/api/core";
import { t } from "@/lib/i18n";
import { isMac } from "@/lib/os";

export interface MenuItem {
  label: string;
  icon?: Component;
  shortcut?: string;
  disabled?: boolean;
  destructive?: boolean;
  action?: () => unknown;
  /** Isi submenu; kalau ada, item ini membuka submenu. */
  children?: MenuEntry[];
}
/** "-" = garis pemisah. */
export type MenuEntry = MenuItem | "-";

const mod = isMac ? "⌘" : "Ctrl+";

/** Linux: WebKit menempel sendiri ke elemen yang fokus. OS lain: hasilnya teks clipboard. */
function paste() {
  invoke<string | null>("paste").then((text) => text && document.execCommand("insertText", false, text)).catch(() => {});
}

/**
 * Menu untuk teks di mana saja: kolom isian yang sedang fokus (klik kanan ikut memfokuskannya),
 * atau teks yang dipilih. Kosong = tidak ada menu, termasuk menu bawaan WebKit.
 */
export function textMenu(): MenuEntry[] {
  const el = document.activeElement;
  // selectionStart null = bukan kolom teks (checkbox, radio, dll).
  const field = (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) && el.selectionStart !== null ? el : null;
  const text = field ? field.value.slice(field.selectionStart!, field.selectionEnd!) : (getSelection()?.toString() ?? "");
  const copy: MenuItem = {
    label: t("Salin", "Copy"),
    icon: Copy,
    shortcut: `${mod}C`,
    // Seperti browser: isi kolom password tidak bisa disalin.
    disabled: !text || field?.type === "password",
    action: () => navigator.clipboard.writeText(text).catch(() => {}),
  };
  if (!field && !(el instanceof HTMLElement && el.isContentEditable)) return text ? [copy] : [];
  const editable = !field || (!field.readOnly && !field.disabled);
  return [
    {
      label: t("Potong", "Cut"),
      icon: Scissors,
      shortcut: `${mod}X`,
      disabled: copy.disabled || !editable,
      action: () => navigator.clipboard.writeText(text).then(() => document.execCommand("delete")).catch(() => {}),
    },
    copy,
    { label: t("Tempel", "Paste"), icon: ClipboardPaste, shortcut: `${mod}V`, disabled: !editable, action: paste },
    "-",
    {
      label: t("Pilih semua", "Select all"),
      icon: TextSelect,
      shortcut: `${mod}A`,
      action: () => (field ? field.select() : document.execCommand("selectAll")),
    },
  ];
}
