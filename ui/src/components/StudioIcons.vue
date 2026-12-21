<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ChevronLeft, ChevronRight, icons, Search } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import { t } from "@/lib/i18n";

const emit = defineEmits<{ close: []; choose: [file: File] }>();
const query = ref("");
const page = ref(0);
const grid = ref<HTMLElement>();
const pageSize = 48;
type IconName = keyof typeof icons;
const keywords: Partial<Record<IconName, string>> = {
  House: "home rumah beranda", Search: "cari pencarian", Heart: "love suka hati", User: "akun profil pengguna orang",
  Settings: "pengaturan setelan", Menu: "hamburger navigasi", Bell: "notifikasi lonceng", Mail: "surat email pesan",
  Star: "bintang favorit", Camera: "kamera foto", Image: "gambar foto", MapPin: "lokasi pin peta",
  ArrowLeft: "panahkiri kembali", ArrowRight: "panahkanan lanjut", ArrowUp: "panahatas", ArrowDown: "panahbawah",
  Plus: "tambah baru", Check: "centang benar", X: "close tutup hapus", Ellipsis: "more lainnya",
  Pencil: "edit sunting ubah pensil", Trash: "hapus sampah",
  Download: "unduh", Upload: "unggah", Folder: "direktori", Calendar: "kalender tanggal",
  ShoppingCart: "belanja keranjang", MessageCircle: "chat pesan obrolan", Bookmark: "penanda simpan", Share2: "bagikan",
  Sun: "cerah matahari", Moon: "gelap bulan", Lock: "kunci aman", Eye: "mata lihat tampilkan",
  Phone: "telepon", Clock: "waktu jam", File: "berkas dokumen", Globe: "dunia bahasa", Save: "simpan",
};
const normalize = (s: string) => s.toLowerCase().replace(/[\s_-]/g, "");
const catalog = [...new Set([...Object.keys(keywords), ...Object.keys(icons)] as IconName[])].map(name => ({
  name, icon: icons[name], slug: normalize(name), aliases: keywords[name]?.split(" ") ?? [],
}));
const results = computed(() => {
  const term = normalize(query.value);
  if (!term) return catalog;
  const matches = catalog.filter(item => item.slug.includes(term) || item.aliases.some(alias => alias.includes(term)));
  const rank = (item: typeof catalog[number]) => item.slug === term || item.aliases.includes(term) ? 0 : item.slug.startsWith(term) ? 1 : 2;
  return matches.sort((a, b) => rank(a) - rank(b));
});
const visible = computed(() => results.value.slice(page.value * pageSize, (page.value + 1) * pageSize));
const pages = computed(() => Math.ceil(results.value.length / pageSize));
watch(query, () => { page.value = 0; });
watch([page, query], () => { if (grid.value) grid.value.scrollTop = 0; });
function choose(name: string, button: HTMLElement) {
  const svg = button.querySelector("svg");
  if (svg) emit("choose", new File([svg.outerHTML], name + ".svg", { type: "image/svg+xml" }));
}
</script>

<template>
  <Dialog :open="true" @update:open="!$event && emit('close')">
    <DialogContent class="flex max-h-[90dvh] flex-col gap-3 p-4 sm:max-w-xl">
      <DialogHeader class="gap-1 text-left">
        <DialogTitle>{{ t("Ikon Lucide", "Lucide icons") }}</DialogTitle>
        <DialogDescription>{{ t("Pilih ikon, lalu atur warnanya di panel Desain.", "Choose an icon, then adjust its fill in Design.") }}</DialogDescription>
      </DialogHeader>
      <InputGroup>
        <InputGroupInput v-model="query" type="search" :placeholder="t('Cari ikon…', 'Search icons…')" :aria-label="t('Cari ikon', 'Search icons')"
          @keydown.enter.prevent="grid?.querySelector('button')?.click()" />
        <InputGroupAddon><Search /></InputGroupAddon>
      </InputGroup>
      <div ref="grid" class="grid h-[min(47dvh,22rem)] min-h-0 grid-cols-4 content-start gap-1 overflow-y-auto px-1 py-1 sm:grid-cols-6">
        <Button v-for="{ name, icon } in visible" :key="name" variant="ghost" class="h-16 min-w-0 flex-col gap-1 px-1"
          :title="name" :aria-label="name" @click="choose(name, $event.currentTarget as HTMLElement)">
          <component :is="icon" />
          <span class="max-w-full truncate text-[10px] text-muted-foreground">{{ name }}</span>
        </Button>
        <p v-if="!visible.length" class="col-span-full py-8 text-center text-sm text-muted-foreground">
          {{ t("Tidak ada ikon yang cocok.", "No matching icons.") }}
        </p>
      </div>
      <div class="flex items-center gap-2 text-xs text-muted-foreground tabular-nums">
        <span class="mr-auto" aria-live="polite">{{ results.length }} {{ t("ikon", "icons") }}</span>
        <template v-if="pages > 1">
          <Button size="icon-sm" variant="outline" :disabled="!page" :aria-label="t('Ikon sebelumnya', 'Previous icons')" @click="page--"><ChevronLeft /></Button>
          {{ page + 1 }} / {{ pages }}
          <Button size="icon-sm" variant="outline" :disabled="page + 1 >= pages" :aria-label="t('Ikon berikutnya', 'Next icons')" @click="page++"><ChevronRight /></Button>
        </template>
      </div>
    </DialogContent>
  </Dialog>
</template>
