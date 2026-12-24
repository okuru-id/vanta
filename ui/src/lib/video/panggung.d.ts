import type { Gambar } from "./gambar.js";
import type { Naskah } from "./skema.js";
export interface Panggung {
  /** Naskah dan model yang dilukis berikutnya. `mutu` = piksel per satuan layar. */
  pasang(naskah: Naskah, gambar: Gambar, horizontal: boolean, mutu?: number): void;
  tutup(): void;
}
/** `null` bila WebGL tidak tersedia. */
export function buatPanggung(): Panggung | null;
