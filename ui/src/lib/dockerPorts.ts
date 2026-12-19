export function dockerPorts(value: string) {
  const ports = new Map<string, { mapping: string; protocol: string; published: boolean }>();
  for (const raw of value.split(",")) {
    const entry = raw.trim();
    if (!entry) continue;
    const match = /^(?:(?:(.+):)?(\d+(?:-\d+)?)->)?(\d+(?:-\d+)?)\/(tcp|udp|sctp)$/i.exec(entry);
    if (!match) {
      ports.set(entry, { mapping: entry, protocol: "", published: false });
      continue;
    }
    const [, address, host, container, protocol] = match;
    // Collapse only equivalent wildcard bindings. Keep specific interfaces separate.
    const key = address === "[::]" || address === "::" ? "0.0.0.0:" + entry.slice(address.length + 1) : entry;
    ports.set(key, {
      mapping: host ? host + " → " + container : container,
      protocol: protocol.toUpperCase(),
      published: !!host,
    });
  }
  return [...ports.values()].sort((a, b) => Number(b.published) - Number(a.published));
}
