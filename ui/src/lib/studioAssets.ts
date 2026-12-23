import { inject, onMounted, onUnmounted, provide, shallowReactive, type InjectionKey, type Ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "vue-sonner";
import { flushDb } from "./db";
import { t } from "./i18n";
import { projectImages, type ImportedImage } from "./studioMedia";
import { validImageSource } from "./studioStyle";
import type { StudioImage, StudioProject } from "./studio";

type Source = (image?: StudioImage) => string | undefined;
const assetKey: InjectionKey<Source> = Symbol("studio-image");
export function useImageSource() { return inject(assetKey)!; }

// Asset rows are outside the vanta-* startup query. Layer copies, overrides and
// undo snapshots share immutable bytes, loaded only when a view needs them.
export function provideStudioAssets(project: Ref<StudioProject>, projectKey: string) {
  const key = (id: string) => "studio-asset/" + projectKey + "/" + id;
  const sources = shallowReactive(new Map<string, string>());
  const loading = new Map<string, Promise<void>>();
  function load(id: string) {
    if (sources.has(id)) return;
    if (!loading.has(id)) {
      const request = invoke<string | null>("kv_get", { key: key(id) }).then(src => {
        if (!src || !validImageSource(src)) throw new Error("invalid");
        sources.set(id, src);
      }).catch(() => {
        sources.set(id, "");
        toast.error(t("Aset gambar tidak dapat dimuat.", "Could not load image asset."));
      }).finally(() => loading.delete(id));
      loading.set(id, request);
    }
    return loading.get(id);
  }
  const source: Source = image => {
    if (!image) return;
    void load(image.assetId);
    return sources.get(image.assetId);
  };
  provide(assetKey, source);

  // A removed image can still be pasted or restored by undo until the editor
  // closes. Flush the document before reclaiming any rows it no longer uses.
  async function prune() {
    if (!project.value.assetIds?.length) return;
    const live = projectImages(project.value.files);
    const unused = project.value.assetIds.filter(id => !live.has(id));
    if (!unused.length) return;
    await flushDb(projectKey);
    // A previous autosave may have failed before flushDb saw it. Never remove
    // an asset that the last successfully saved design still references.
    const saved = await invoke<string | null>("kv_get", { key: projectKey });
    if (saved) {
      const persisted = projectImages((JSON.parse(saved) as StudioProject).files);
      if (unused.some(id => persisted.has(id))) return;
    }
    for (const id of unused) await invoke("kv_set", { key: key(id), value: null });
    project.value.assetIds = project.value.assetIds?.filter(id => !unused.includes(id));
  }
  const cleanup = () => void prune().catch(() => { /* Retry when Studio reopens. */ });
  onMounted(cleanup);
  onUnmounted(cleanup);

  // Save all new bytes before committing the layer batch. A failed write or a
  // page change mid-import must leave the original document intact.
  async function store(batch: ImportedImage[], current: () => boolean) {
    const added = new Map<string, string>();
    const images: StudioImage[] = [];
    try {
      for (const { image, source } of batch) {
        const known = [...sources, ...added].find(([, value]) => value === source);
        if (known) images.push({ ...image, assetId: known[0] });
        else {
          await invoke("kv_set", { key: key(image.assetId), value: source });
          added.set(image.assetId, source);
          images.push(image);
        }
      }
      if (!current()) return;
      for (const [id, value] of added) sources.set(id, value);
      if (added.size) project.value.assetIds = [...(project.value.assetIds ?? []), ...added.keys()];
      added.clear();
      return images;
    } finally {
      for (const id of added.keys()) await invoke("kv_set", { key: key(id), value: null }).catch(() => {});
    }
  }
  return { store, source, ready: () => Promise.all(loading.values()) };
}
