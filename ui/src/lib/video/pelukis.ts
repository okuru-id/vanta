import type { Convert } from "./audio";
import type { Reply, Results, Task } from "./pelukis.worker";

/** Worker untuk pekerjaan berat menu Video; satu tugas sekaligus, dan wajib ditutup. */
export function painter(convert?: Convert) {
  const worker = new Worker(new URL("./pelukis.worker.ts", import.meta.url), { type: "module" });
  return {
    ask: <K extends Task["kind"]>(task: Extract<Task, { kind: K }>, transfer: Transferable[] = []) => new Promise<Results[K]>((ok, fail) => {
      worker.onmessage = ({ data }: MessageEvent<Reply>) => {
        if ("error" in data) fail(new Error(data.error));
        else if ("result" in data) ok(data.result as Results[K]);
        // Worker tidak bisa memanggil Rust sendiri, jadi FFmpeg dijalankan lewat halaman.
        else convert!(data.pcm, data.rate, data.tempo).then(pcm => worker.postMessage(pcm, [pcm]), fail);
      };
      worker.onerror = e => fail(new Error(e.message || "Worker"));
      worker.postMessage(task, transfer);
    }),
    close: () => worker.terminate(),
  };
}
