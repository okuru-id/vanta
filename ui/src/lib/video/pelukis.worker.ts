// Pekerjaan berat menu Video di luar thread halaman, supaya aplikasi tetap lancar: melukis dan
// memampatkan gambar saat merender, menyiapkan narasi, dan mencampurnya dengan musik.
import font600 from "@/assets/video/font-600.ttf";
import font800 from "@/assets/video/font-800.ttf";
import { fit, mix, recordingClips } from "./audio";
import { FPS, buatPelukis, ukuranVideo, type Orientation, type Waktu } from "./mesin.js";
import type { Naskah } from "./skema.js";

export type Task =
  | { kind: "clips"; pcm: Int16Array; cuts: number[] }
  | { kind: "fit"; script: Naskah; clips: ArrayBuffer[]; rate: number; slowest: number }
  | { kind: "mix"; time: Waktu; lines: Float32Array[]; music?: Int16Array; volume: number }
  | { kind: "script"; script: Naskah; time: Waktu; icons: Map<string, ImageBitmap>; orientation?: Orientation }
  | { kind: "frames"; from: number; to: number }
  | { kind: "encode"; images: ImageBitmap[] };
export interface Results { clips: ArrayBuffer[]; fit: Awaited<ReturnType<typeof fit>>; mix: ArrayBuffer; script: null; frames: ArrayBuffer; encode: ArrayBuffer }
export type Reply = { result: Results[keyof Results] } | { error: string } | { pcm: Int16Array; rate: number; tempo: number };

const page = self as unknown as { fonts: FontFaceSet; onmessage: (e: MessageEvent<Task | ArrayBuffer>) => void; postMessage(message: Reply, transfer?: Transferable[]): void };
let surface: OffscreenCanvas, draw: ReturnType<typeof buatPelukis>, converted: (pcm: ArrayBuffer) => void;

const jpeg = () => surface.convertToBlob({ type: "image/jpeg", quality: .95 });

async function work(task: Task): Promise<Results[keyof Results]> {
  switch (task.kind) {
    case "clips": return recordingClips(task.pcm, task.cuts);
    case "fit": return fit(task.script, task.clips, task.rate, (pcm, rate, tempo) => new Promise(done => { converted = done; page.postMessage({ pcm, rate, tempo }); }), task.slowest);
    case "mix": return mix(task.time, task.lines, task.music, task.volume).buffer;
    case "script": {
      await Promise.all([[600, font600], [800, font800]].map(async ([weight, url]) => page.fonts.add(await new FontFace(`VideoSans${weight}`, `url(${url})`).load())));
      const { width, height } = ukuranVideo(task.orientation);
      surface = new OffscreenCanvas(width, height);
      draw = buatPelukis(surface.getContext("2d")!, task.script, task.time, task.icons);
      return null;
    }
    case "frames": {
      const frames: Blob[] = [];
      for (let f = task.from; f < task.to; f++) {
        draw(f / FPS);
        frames.push(await jpeg());
      }
      return new Blob(frames).arrayBuffer();
    }
    // Gaya Three.js dilukis halaman, karena worker WebKitGTK tidak punya WebGL.
    case "encode": {
      const frames: Blob[] = [];
      for (const image of task.images) {
        surface ??= new OffscreenCanvas(image.width, image.height);
        surface.getContext("2d")!.drawImage(image, 0, 0);
        image.close();
        frames.push(await jpeg());
      }
      return new Blob(frames).arrayBuffer();
    }
  }
}
page.onmessage = ({ data }) => {
  if (data instanceof ArrayBuffer) converted(data);
  // Galat dikirim sebagai pesan: penolakan promise di worker tidak sampai ke halaman.
  else void work(data).then(result => page.postMessage({ result }, result instanceof ArrayBuffer ? [result] : []), e => page.postMessage({ error: e instanceof Error ? e.message : String(e) }));
};
