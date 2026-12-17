/** Keep one block per project so collapsing and reordering don't depend on mounted rows. */
export function projectLayout<T>(projects: Map<string, T[]>, expanded: (path: string) => boolean, rem: number) {
  const header = 2 * rem; // h-8
  const stride = 1.75 * rem + 1; // size-7 options button and space-y-px
  const blocks = [];
  let top = 0;
  for (const [path, families] of projects) {
    const count = expanded(path) ? families.length : 0;
    const start = top + header;
    const end = start + count * stride - Number(count > 0);
    blocks.push({ path, index: blocks.length, families, count, top, start, end });
    top = end + rem / 8;
  }
  return { blocks, stride, height: blocks.at(-1)?.end ?? 0 };
}

export function projectWindow<T>(layout: ReturnType<typeof projectLayout<T>>, scrollTop: number, height: number, drag: string | null) {
  const { blocks, stride } = layout;
  const overscan = 5 * stride;
  const top = Math.max(0, Math.min(scrollTop, layout.height - height));
  const from = top - overscan;
  const to = top + height + overscan;
  let low = 0, high = blocks.length;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (blocks[mid].end <= from) low = mid + 1;
    else high = mid;
  }
  let stop = low;
  while (stop < blocks.length && blocks[stop].top < to) stop++;
  const mounted = blocks.slice(low, stop);
  // Removing the drag handle would release pointer capture during edge scrolling.
  if (drag !== null) {
    const pinned = blocks.find(block => block.path === drag);
    if (pinned && pinned.index < low) mounted.unshift(pinned);
    if (pinned && pinned.index >= stop) mounted.push(pinned);
  }
  return mounted.map(block => {
    const first = Math.max(0, Math.min(block.count, Math.floor((from - block.start) / stride)));
    const last = Math.min(block.count, Math.max(first, Math.ceil((to - block.start) / stride)));
    return { ...block, offset: first * stride, rows: block.families.slice(first, last) };
  });
}
