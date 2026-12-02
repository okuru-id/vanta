<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useStorage } from "@vueuse/core";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { t } from "@/lib/i18n";
import { confirm } from "@/lib/confirm";
import { tabTitle, type TermTab } from "@/lib/split";
defineProps<{ tabs: TermTab[] }>();
const emit = defineEmits<{ run: [tab: number, command: string] }>();
interface Snippet {
  id: string;
  name: string;
  tag: string;
  command: string;
  favorite: boolean;
}
const snippets = useStorage<Snippet[]>("vanta-snippets", []);
const empty = () => ({ id: "", name: "", tag: "", command: "", favorite: false });
const draft = ref(empty()),
  query = ref(""),
  tag = ref(""),
  stars = ref(false),
  selected = ref<Snippet>(),
  target = ref(0);
const editing = ref(false);
/** Pilihan dropdown tidak boleh kosong, jadi "semua tag" diberi nilai sendiri. */
const ALL = "\u0000all";
const tagFilter = computed({ get: () => tag.value || ALL, set: (v: string) => (tag.value = v === ALL ? "" : v) });
const values = ref<Record<string, string>>({});
const variables = computed(() => [
  ...new Set([...(selected.value?.command.matchAll(/\{\{(\w+)\}\}/g) || [])].map((m) => m[1])),
]);
const command = computed(() => selected.value?.command.replace(/\{\{(\w+)\}\}/g, (_, v) => values.value[v] || "") || "");
watch(selected, () => (values.value = {}));
const rows = computed(() =>
  snippets.value.filter(
    (s) =>
      (!stars.value || s.favorite) &&
      (!tag.value || tag.value === s.tag) &&
      (s.name + " " + s.command).toLowerCase().includes(query.value.toLowerCase()),
  ),
);
function save() {
  const item = { ...draft.value, id: draft.value.id || crypto.randomUUID() };
  snippets.value = [item, ...snippets.value.filter((s) => s.id !== item.id)];
  draft.value = empty();
  selected.value = undefined;
  editing.value = false;
}
async function remove(s: Snippet) {
  if (
    !(await confirm({
      title: t("Hapus snippet?", "Delete snippet?"),
      description: s.name,
      action: t("Hapus", "Delete"),
      destructive: true,
    }))
  )
    return;
  snippets.value = snippets.value.filter((x) => x.id !== s.id);
  selected.value = undefined;
  draft.value = empty();
}
</script>
<template>
  <section class="workspace-tool">
    <Button
      v-if="!editing"
      class="self-end"
      @click="
        draft = empty();
        editing = true;
      "
      >{{ t("Tambah snippet", "New snippet") }}</Button
    >
    <form v-if="editing" class="tool-form" @submit.prevent="save">
      <label>{{ t("Nama", "Name") }}<input v-model="draft.name" required /></label
      ><label>Tag<input v-model="draft.tag" /></label>
      <label class="basis-full"
        >{{ t("Perintah", "Command") }}<textarea v-model="draft.command" required placeholder="echo {{name}}" />
      </label>
      <Button :disabled="!draft.name.trim() || !draft.command.trim()">{{
        t("Simpan snippet", "Save snippet")
      }}</Button><Button
        type="button"
        variant="ghost"
        @click="
          draft = empty();
          editing = false;
        "
        >{{ t("Batal", "Cancel") }}</Button
      >
    </form>
    <div class="flex flex-wrap gap-2">
      <input v-model="query" :placeholder="t('Cari snippet…', 'Search snippets…')" /><Select v-model="tagFilter">
        <SelectTrigger class="w-44" :aria-label="t('Tag', 'Tag')"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem :value="ALL">{{ t("Semua tag", "All tags") }}</SelectItem>
          <SelectItem v-for="v in new Set(snippets.map((s) => s.tag).filter(Boolean))" :key="v" :value="v">{{ v }}</SelectItem>
        </SelectContent>
      </Select><Button variant="outline" :aria-pressed="stars" @click="stars = !stars"
        >{{ stars ? "★" : "☆" }} {{ t("Favorit", "Favorites") }}</Button
      >
    </div>
    <article v-for="s in rows" :key="s.id" class="tool-row">
      <div class="flex-1">
        <strong>{{ s.name }}</strong
        ><small>{{ s.tag }}</small>
      </div>
      <Button size="sm" variant="ghost" aria-label="Favorite" :aria-pressed="s.favorite" @click="s.favorite = !s.favorite">{{
        s.favorite ? "★" : "☆"
      }}</Button>
      <Button
        size="sm"
        variant="ghost"
        @click="
          draft = { ...s };
          editing = true;
        "
        >Edit</Button
      ><Button size="sm" variant="ghost" @click="remove(s)">{{ t("Hapus", "Delete") }}</Button>
      <Button size="sm" variant="outline" @click="selected = s">{{ t("Siapkan", "Prepare") }}</Button>
    </article>
    <p v-if="!rows.length">{{ t("Tidak ada snippet yang ditampilkan.", "No snippets to display.") }}</p>
    <form v-if="selected" class="tool-form" @submit.prevent="emit('run', target, command)">
      <label v-for="v in variables" :key="v">{{ v }}<input v-model="values[v]" required /></label>
      <div class="flex items-center gap-2.5 text-sm">
        Terminal
        <Select v-model="target">
          <SelectTrigger class="w-64" aria-label="Terminal"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem :value="0">{{ t("Terminal lokal baru", "New local terminal") }}</SelectItem>
            <SelectItem v-for="tab in tabs.filter((x) => !x.transfer)" :key="tab.key" :value="tab.key">{{ tabTitle(tab) }}</SelectItem>
          </SelectContent>
        </Select>
      </div>
      <pre class="basis-full whitespace-pre-wrap">{{ command }}</pre>
      <Button>{{ t("Jalankan", "Run") }}</Button>
    </form>
  </section>
</template>
