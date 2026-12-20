export interface AgentProvider {
  id: string;
  baseUrl: string;
  models: string[];
}

export interface AgentProviderDraft {
  rowId: string;
  id: string;
  baseUrl: string;
  models: string;
  apiKey: string;
}

export function isOpenCode(command: string) {
  return /(?:^|[\s/\\'"])(?:@opencode\/cli|opencode(?:@[\w.-]+)?(?:\.cmd|\.exe)?)(?=[\s'"]|$)/i.test(command)
    && /(?:^|\s)(?:acp|--acp)(?:\s|$)/i.test(command);
}

export function isJcode(command: string) {
  return /(?:^|[\s/\\'"])jcode(?:\.cmd|\.exe)?(?=[\s'"]|$)/i.test(command)
    && /(?:^|\s)acp(?:\s|$)/.test(command);
}

export function providerKey(agent: "OPENCODE" | "JCODE", id: string) {
  return `VANTA_${agent}_KEY_` + id.toUpperCase().replace(/-/g, "_");
}

export function providerModels(models: string) {
  return [...new Set(models.split(/\r?\n/).map(model => model.trim()).filter(Boolean))];
}

export function providerBaseUrl(value: string) {
  try {
    const url = new URL(value.trim());
    if (["http:", "https:"].includes(url.protocol) && !url.username && !url.password && !url.search && !url.hash) {
      return url.href.replace(/\/+$/, "");
    }
  } catch {
    // The user can complete the URL before saving or testing.
  }
  return "";
}
