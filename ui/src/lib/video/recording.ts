// Rekaman narasi milik pengguna. PCM-nya disimpan `video.rs`; proyek hanya menyimpan ID dan batas potongannya.
import { invoke } from "@tauri-apps/api/core";

/** `lines` = narasi saat direkam, untuk mengetahui kalimat yang berubah sesudahnya. `cuts` dalam detik. */
export interface Recording { id: string; name: string; cuts: number[]; doubt: number[]; lines: string[] }

let last: { id: string; pcm: Promise<Int16Array> } | undefined;
export function recordingPcm(id: string) {
  if (last?.id !== id) {
    const pcm = invoke<ArrayBuffer>("video_recording", { id }).then(b => new Int16Array(b));
    last = { id, pcm };
    pcm.catch(() => { if (last?.pcm === pcm) last = undefined; });
  }
  return last.pcm;
}
export const deleteRecording = (id?: string) => { if (id) void invoke("video_recording_delete", { id }).catch(() => {}); };
