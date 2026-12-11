import { reactive } from "vue";

/** User-controlled expansion state of one turn's activity summary. It lives outside the
 *  components so streaming re-renders, pagination, and thread switches never reset it. */
export interface TurnDisclosure {
  open: boolean;
  view: "activity" | "timeline";
  /** Category id → expanded. */
  sections: Record<string, boolean>;
  /** Item key → expanded. */
  items: Record<string, boolean>;
  /** Category/timeline id → number of rows shown. */
  limits: Record<string, number>;
}

const MAX = 400;
const states = new Map<string, TurnDisclosure>();

export function turnDisclosure(key: string): TurnDisclosure {
  let state = states.get(key);
  if (state) {
    // Refresh recency for the bounded cache.
    states.delete(key);
    states.set(key, state);
    return state;
  }
  state = reactive<TurnDisclosure>({ open: false, view: "activity", sections: {}, items: {}, limits: {} });
  states.set(key, state);
  if (states.size > MAX) states.delete(states.keys().next().value!);
  return state;
}
