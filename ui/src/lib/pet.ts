import { reactive } from "vue";

/** Penghubung chat Agent yang melayang (browser penuh) dengan pet di App. */
export const petChat = reactive({
  /** Chat sedang melayang di atas browser. */
  floating: false,
  /** Chat disembunyikan ke pet; klik pet untuk membukanya lagi. */
  hidden: false,
  /** Balon ucapan pet; kosong = tidak tampil. */
  say: "",
  tone: "" as "" | "work" | "ask" | "done",
  /** Posisi kiri-atas pet di layar (px); null = pojok kanan bawah. Chat melayang menempel di sampingnya. */
  pos: null as { x: number; y: number } | null,
  /** Lebar/tinggi pet (px). */
  size: 96,
});
