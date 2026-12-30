export type HtmlPreviewMode = "code" | "split" | "preview";

export const HTML_FILE_PATTERN = /\.html?$/i;

export function isHtmlFile(name: string): boolean {
  return HTML_FILE_PATTERN.test(name);
}

export function normalizeHtmlPreviewMode(value: unknown): HtmlPreviewMode | null {
  return value === "code" || value === "split" || value === "preview" ? value : null;
}

/** Kembalikan isi draf saat file belum disimpan, atau null agar server membaca dari disk. */
export function liveHtmlDraft(dirty: boolean, text: string | null | undefined): string | null {
  return dirty && typeof text === "string" ? text : null;
}
