import {
  center, rotate, type Box, type Interaction, type Point, type PrototypeFlow, type SceneItem, type TransitionKind,
} from "./studio";

export type OverlayLink = Extract<Interaction, { action: "overlay" }>;
export type Motion = Pick<Interaction, "transition" | "duration">;
export const defaultMotion: Motion = { transition: "fade", duration: 300 };

export function connect(action: Interaction["action"], target: string, previous?: Interaction): Interaction {
  const { transition, duration } = previous ?? defaultMotion;
  if (action === "overlay") {
    const position = previous?.action === "overlay" ? previous.position : "center";
    return { action, target, position, transition, duration };
  }
  if (action === "navigate") return { action, target, transition, duration };
  return { action, transition, duration };
}

// layout() visits parents first. Only the outermost frame is a screen, so a nested
// button frame is a hotspot on its parent screen. Instance contents belong to the root.
export function prototypeGraph(scene: SceneItem[], flow?: PrototypeFlow, includeHidden = false) {
  const screens = new Map<string, SceneItem>();
  const owners = new Map<string, string>();
  const sources = new Map<string, SceneItem>();
  for (const item of scene) {
    if (item.instanceRoot || (!includeHidden && item.concealed)) continue;
    let screen = item.parent && owners.get(item.parent);
    if (!screen && item.kind === "frame") {
      screens.set(item.id, item);
      screen = item.id;
    }
    if (screen) {
      owners.set(item.id, screen);
      sources.set(item.id, item);
    }
  }
  const links = new Map<string, Interaction>();
  if (flow) for (const [id, link] of Object.entries(flow.links)) {
    const owner = owners.get(id);
    if (!owner || "target" in link && (!screens.has(link.target) || link.target === owner)) continue;
    links.set(id, link);
  }
  const start = flow?.start && screens.has(flow.start) ? flow.start : screens.keys().next().value;
  return { screens, sources, owners, links, start };
}
export type PrototypeGraph = ReturnType<typeof prototypeGraph>;

// Deleting a frame and its incoming links is a single edit. Hiding it is reversible
// independently, so dormant links and the chosen start frame stay in the document.
export function cleanFlow(scene: SceneItem[], flow?: PrototypeFlow): PrototypeFlow | undefined {
  if (!flow) return;
  const { links, screens } = prototypeGraph(scene, flow, true);
  const start = flow.start && screens.has(flow.start) ? flow.start : undefined;
  if (!start && !links.size) return;
  if (start === flow.start && links.size === Object.keys(flow.links).length) return flow;
  return { start, links: Object.fromEntries(links) };
}

export function setLink(flow: PrototypeFlow | undefined, id: string, link?: Interaction): PrototypeFlow {
  const links = { ...flow?.links };
  if (link) links[id] = link;
  else delete links[id];
  return { start: flow?.start, links };
}

export function frameAt(graph: PrototypeGraph, source: string, point: Point) {
  let hit: SceneItem | undefined;
  for (const frame of graph.screens.values()) {
    if (frame.id === graph.owners.get(source)) continue;
    const c = center(frame);
    const local = rotate({ x: point.x - c.x, y: point.y - c.y }, -(frame.rotation ?? 0));
    if (Math.abs(local.x) <= frame.width / 2 && Math.abs(local.y) <= frame.height / 2) hit = frame;
  }
  return hit;
}

export function port(box: Box, side: -1 | 1 = 1) {
  const c = center(box);
  const edge = rotate({ x: side * box.width / 2, y: 0 }, box.rotation ?? 0);
  return { x: c.x + edge.x, y: c.y + edge.y };
}

export interface Playback {
  screen: string;
  history: { screen: string; motion: Motion }[];
  overlay?: OverlayLink;
  motion: Motion;
}
export function startPlayback(screen: string): Playback {
  return { screen, history: [], motion: { transition: "instant", duration: 0 } };
}

const reverse: Record<TransitionKind, TransitionKind> = {
  instant: "instant", fade: "fade", left: "right", right: "left", up: "down", down: "up",
};

// The history belongs to the presentation. Closing a modal never pushes a screen.
export function goBack(state: Playback, motion?: Motion): Playback {
  const last = state.history.at(-1);
  const from = state.overlay ?? last?.motion;
  if (!from) return state;
  const effect = motion ?? { transition: reverse[from.transition], duration: from.duration };
  if (state.overlay) return { ...state, overlay: undefined, motion: effect };
  return { screen: last!.screen, history: state.history.slice(0, -1), motion: effect };
}

export function follow(state: Playback, link: Interaction): Playback {
  const motion = { transition: link.transition, duration: link.duration };
  if (link.action === "back") return goBack(state, motion);
  if (link.action === "close") return state.overlay ? goBack(state, motion) : state;
  if (link.action === "overlay") return { ...state, overlay: link, motion };
  if (link.target === state.screen) return state.overlay ? goBack(state, motion) : state;
  const history = [...state.history.slice(-99), { screen: state.screen, motion }];
  return { screen: link.target, history, motion };
}
