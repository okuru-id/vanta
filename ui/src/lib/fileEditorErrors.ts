import { t } from "@/lib/i18n";

export function fileEditorError(error: unknown): string {
  switch (String(error)) {
    case "too_large": return t("Editor mendukung file hingga 1 MiB.", "The editor supports files up to 1 MiB.");
    case "not_text": return t("File ini bukan teks UTF-8 yang didukung.", "This file is not supported UTF-8 text.");
    case "not_regular": return t("Editor hanya membuka file biasa, bukan tautan atau perangkat.", "The editor only opens regular files, not links or devices.");
    case "changed_on_disk": return t("File berubah di luar Vanta. Salin suntinganmu sebelum membuka ulang file.", "The file changed outside Vanta. Copy your edits before reopening it.");
    case "missing_file": return t("File sudah tidak ada di lokasi ini.", "The file is no longer at this location.");
    case "permission_denied": return t("Izin file atau folder tidak memungkinkan tindakan ini.", "File or folder permissions do not allow this action.");
    default: return t("File tidak dapat diakses. Coba buka kembali.", "Could not access this file. Try opening it again.");
  }
}
