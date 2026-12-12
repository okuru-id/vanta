import { useDb } from "@/lib/db";

export interface ProxyEndpoint {
  protocol: "http" | "https" | "socks5";
  host: string;
  port: number;
}

export type ProxyCheck = { checkedAt: number } & (
  { alive: true; latencyMs: number; exitIp: string; supportsHttps?: boolean }
  | { alive: false; reason?: string }
);

export interface ProxyRow { url: string; endpoint: ProxyEndpoint }

export function useProxyInventory() {
  const endpoints = useDb<ProxyRow[]>("vanta-proxy-endpoints", []);
  const history = useDb<Record<string, ProxyCheck[]>>("vanta-proxy-check-history", {});
  const weekMs = 7 * 24 * 60 * 60 * 1000;

  function recentChecks(url: string) {
    return (history.value[url] ?? []).filter(item => item.checkedAt >= Date.now() - weekMs);
  }

  function recordCheck(url: string, result: ProxyCheck) {
    if (!endpoints.value.some(row => row.url === url)) return;
    const checkedAt = result.checkedAt < 1e12 ? result.checkedAt * 1000 : result.checkedAt;
    const recent = recentChecks(url);
    const check = { ...result, checkedAt };
    history.value[url] = [check, ...recent].sort((a, b) => b.checkedAt - a.checkedAt).slice(0, 10);
  }

  return { endpoints, history, recentChecks, recordCheck };
}

export function proxyEndpointUrl({ protocol, host, port }: ProxyEndpoint) {
  const address = host.includes(":") && !host.startsWith("[") ? `[${host}]` : host;
  return `${protocol}://${address}:${port}`;
}

export const proxyBrowserNames = {
  chrome: "Google Chrome",
  chromium: "Chromium",
  edge: "Microsoft Edge",
} as const;
export type ProxyBrowser = keyof typeof proxyBrowserNames;

export const proxyAgentNames = {
  claude: "Claude Code",
  codex: "Codex CLI",
} as const;
export type ProxyAgent = keyof typeof proxyAgentNames;

export interface ProxyAgentLaunch {
  agent: ProxyAgent;
  endpoint: ProxyEndpoint;
  cwd: string;
}
