import { provide, ref, type InjectionKey, type Ref } from "vue";
import { useElementSize } from "@vueuse/core";

export const tableWidthKey: InjectionKey<Readonly<Ref<number>>> = Symbol("tableWidth");
export const compactActionsKey: InjectionKey<Readonly<Ref<boolean>>> = Symbol("compactActions");

// One observer per table, including when a sidebar changes the available space.
export function useTableRoot() {
  const root = ref<HTMLElement | null>(null);
  provide(tableWidthKey, useElementSize(root).width);
  return root;
}
