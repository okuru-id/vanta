/** Only idle resources count towards this budget. Views keep their own references. */
export class ByteCache {
  private items = new Map<object, { bytes: number; dispose: () => void }>();
  private used = 0;
  private readonly limit: number;
  constructor(limit: number) { this.limit = limit; }

  remove(key: object) {
    const old = this.items.get(key);
    if (!old) return;
    this.items.delete(key);
    this.used -= old.bytes;
  }

  keep(key: object, bytes: number, dispose: () => void) {
    this.remove(key);
    this.items.set(key, { bytes, dispose });
    this.used += bytes;
    while (this.used > this.limit) {
      const [first, item] = this.items.entries().next().value!;
      this.remove(first);
      item.dispose();
    }
  }

  clear() {
    for (const item of this.items.values()) item.dispose();
    this.items.clear();
    this.used = 0;
  }
}

export const chatCache = new ByteCache(32 * 1024 * 1024);
