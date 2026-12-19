export interface PickerChoice {
  value: string;
  name: string;
  command?: string;
  account?: string;
  team?: boolean;
  defaultModel?: string;
  knownModels?: { id: string; label: string }[];
}

export interface PickerAccount extends PickerChoice {
  accountLabel: string;
}

export interface PickerProvider {
  key: string;
  label: string;
  command: string;
  team?: boolean;
  accounts: PickerAccount[];
}

export interface PickerModelRow {
  value: string;
  name: string;
  description?: string | null;
  group: string;
  providers: string[];
}

export interface AllProviderModelEntry {
  profileValue: string;
  modelValue: string;
  name: string;
  description?: string | null;
  meta: string;
  active: boolean;
  isDefault: boolean;
}

export interface AllProviderSection {
  provider: PickerProvider;
  active: boolean;
  accounts: PickerAccount[];
  models: AllProviderModelEntry[];
}

const PROVIDER_RULES: { key: string; label: string; pattern: RegExp }[] = [
  { key: "jcode", label: "Jcode", pattern: /(?:^|[\s/\\"'])jcode(?:\.exe)?(?=$|[\s"'])/i },
  { key: "claude", label: "Claude", pattern: /claude/i },
  { key: "codex", label: "Codex", pattern: /\bcodex\b/i },
  { key: "gemini", label: "Gemini CLI", pattern: /\bgemini\b/i },
  { key: "qwen", label: "Qwen Code", pattern: /\bqwen\b/i },
  { key: "opencode", label: "OpenCode", pattern: /\bopencode\b/i },
  { key: "goose", label: "Goose", pattern: /\bgoose\b/i },
  { key: "auggie", label: "Auggie", pattern: /\bauggie\b/i },
  { key: "antigravity", label: "Antigravity", pattern: /^agy(?:\s|$)|antigravity/i },
  { key: "minimax", label: "MiniMax Code", pattern: /^mcode(?:\s|$)|minimax/i },
  { key: "pi", label: "Pi", pattern: /^pi(?:\s|$)|\bpi-acp\b/i },
  { key: "qoder", label: "Qoder", pattern: /qoder/i },
  { key: "copilot", label: "Copilot", pattern: /copilot/i },
  { key: "vibe", label: "Vibe", pattern: /\bvibe-acp\b|^vibe(?:\s|$)|mistral/i },
];

function escapeRegex(value: string) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function stripAccountSuffix(name: string, account?: string) {
  const trimmed = name.trim();
  const acct = account?.trim();
  if (acct) {
    const exact = new RegExp(`\\s*\\(${escapeRegex(acct)}\\)$`, "i");
    const stripped = trimmed.replace(exact, "").trim();
    if (stripped) return stripped;
  }
  return trimmed.replace(/\s*\([^)]+\)$/, "").trim() || trimmed;
}

export function providerIdentity(item: Pick<PickerChoice, "name" | "command" | "account" | "team">): { key: string; label: string } {
  if (item.team) return { key: "orchestrator", label: "Orchestrator" };
  const command = (item.command ?? "").trim();
  const name = item.name.trim();
  const byCommand = command ? PROVIDER_RULES.find((rule) => rule.pattern.test(command)) : undefined;
  if (byCommand) return { key: byCommand.key, label: byCommand.label };
  const byName = name ? PROVIDER_RULES.find((rule) => rule.pattern.test(name)) : undefined;
  if (byName) return { key: byName.key, label: byName.label };
  const normalizedCommand = command
    .replace(/\s+--dangerously-skip-permissions(?=\s|$)/g, "")
    .replace(/\s+/g, " ")
    .toLowerCase();
  const baseName = stripAccountSuffix(name, item.account);
  if (normalizedCommand) return { key: `cmd:${normalizedCommand}`, label: baseName || command };
  return { key: `name:${baseName.toLowerCase()}`, label: baseName || name };
}

export function formatAccountLabel(
  item: Pick<PickerChoice, "name" | "account" | "team">,
  providerLabel: string,
  defaultLabel = "Default",
): string {
  const name = item.name.trim();
  if (item.team) return name;
  const account = item.account?.trim();
  if (account) {
    const standard = new RegExp(`^${escapeRegex(providerLabel)}\\s*\\(${escapeRegex(account)}\\)$`, "i");
    if (standard.test(name) || name.toLowerCase() === providerLabel.toLowerCase()) return account;
    return name || account;
  }
  const parenMatch = new RegExp(`^${escapeRegex(providerLabel)}\\s*\\((.+)\\)$`, "i").exec(name);
  if (parenMatch?.[1]?.trim()) return parenMatch[1].trim();
  if (name.toLowerCase() === providerLabel.toLowerCase()) return defaultLabel;
  return name || defaultLabel;
}

/**
 * Group flat switcher choices (orchestrators + agent profiles/accounts) into one provider entry per provider.
 * Preserves first-seen order within teams and within agents.
 */
export function groupSwitcherProviders(
  groups: { label: string; items: PickerChoice[] }[],
  defaultLabel = "Default",
  orchestratorLabel = "Orchestrators",
): { teams: PickerProvider | null; providers: PickerProvider[] } {
  const teamItems: PickerAccount[] = [];
  const map = new Map<string, PickerProvider>();

  for (const group of groups) {
    for (const item of group.items) {
      if (item.team) {
        teamItems.push({ ...item, accountLabel: item.name.trim() });
        continue;
      }
      const { key, label } = providerIdentity(item);
      const account: PickerAccount = {
        ...item,
        accountLabel: formatAccountLabel(item, label, defaultLabel),
      };
      const existing = map.get(key);
      if (existing) {
        existing.accounts.push(account);
      } else {
        map.set(key, {
          key,
          label,
          command: item.command ?? "",
          accounts: [account],
        });
      }
    }
  }

  const teams: PickerProvider | null = teamItems.length
    ? {
        key: "orchestrator",
        label: teamItems.length === 1 ? teamItems[0].name : orchestratorLabel,
        command: "",
        team: true,
        accounts: teamItems,
      }
    : null;

  return { teams, providers: [...map.values()] };
}

export function findProviderForValue(
  allProviders: PickerProvider[],
  value: string,
): PickerProvider | undefined {
  return allProviders.find((provider) => provider.accounts.some((account) => account.value === value));
}

/**
 * Build searchable provider sections for the "All providers" view.
 * Deduplicates cached models within a multi-account provider while preserving live models for the active provider.
 */
export function buildAllProviderSections(params: {
  allProviders: PickerProvider[];
  activeValue: string;
  activeModelValue: string;
  activeRows: PickerModelRow[];
  activeDefaultModel?: string;
  query: string;
}): AllProviderSection[] {
  const term = params.query.trim().toLowerCase();
  const sections: AllProviderSection[] = [];

  for (const provider of params.allProviders) {
    const activeAccount = provider.accounts.find((a) => a.value === params.activeValue);
    const isActive = !!activeAccount;
    const providerMatches = !term || provider.label.toLowerCase().includes(term);

    const matchingAccounts = provider.accounts.filter((account) => {
      if (!term || providerMatches) return true;
      return [account.name, account.accountLabel, account.account ?? "", account.defaultModel ?? ""]
        .join(" ")
        .toLowerCase()
        .includes(term);
    });

    // Build deduplicated model list for this provider.
    const rawModels: AllProviderModelEntry[] = [];
    if (isActive && params.activeRows.length) {
      for (const row of params.activeRows) {
        rawModels.push({
          profileValue: activeAccount.value,
          modelValue: row.value,
          name: row.name,
          description: row.description,
          meta: row.providers.join(", ") || row.group,
          active: row.value === params.activeModelValue,
          isDefault: params.activeDefaultModel === row.value,
        });
      }
    } else if (!provider.team) {
      // Pick models from active account, or default/first account that has cached knownModels.
      const preferredOrder = [
        ...(activeAccount ? [activeAccount] : []),
        ...provider.accounts.filter((a) => a !== activeAccount && !a.account?.trim()),
        ...provider.accounts.filter((a) => a !== activeAccount && !!a.account?.trim()),
      ];
      const sourceAccount = preferredOrder.find((a) => a.knownModels?.length);
      if (sourceAccount?.knownModels?.length) {
        const seen = new Set<string>();
        for (const model of sourceAccount.knownModels) {
          if (seen.has(model.id)) continue;
          seen.add(model.id);
          rawModels.push({
            profileValue: sourceAccount.value,
            modelValue: model.id,
            name: model.label || model.id,
            meta: "",
            active: isActive && model.id === params.activeModelValue,
            isDefault: sourceAccount.defaultModel === model.id,
          });
        }
      }
    }

    const matchingModels = rawModels.filter((model) => {
      if (!term || providerMatches) return true;
      return [model.name, model.modelValue, model.meta, provider.label]
        .join(" ")
        .toLowerCase()
        .includes(term);
    });

    // Include section if provider matches, or any of its accounts or models match.
    if (!term || providerMatches || matchingAccounts.length > 0 || matchingModels.length > 0) {
      sections.push({
        provider,
        active: isActive,
        accounts: matchingAccounts.length ? matchingAccounts : provider.accounts,
        models: matchingModels,
      });
    }
  }

  return sections;
}

export interface KnownAgentModel {
  id: string;
  label: string;
}

export const MAX_KNOWN_AGENT_MODELS = 500;

/**
 * Sanitize and deduplicate announced ACP models for caching, ensuring the currently active
 * model (`pinnedId`) is retained even when a multi-provider agent (such as Pi) exposes many models.
 */
export function normalizeKnownModels(
  models: { id: string; label: string }[],
  pinnedId?: string,
  limit = MAX_KNOWN_AGENT_MODELS,
): KnownAgentModel[] {
  const unique = new Map<string, KnownAgentModel>();
  const sanitize = ({ id, label }: { id: string; label: string }): KnownAgentModel | null => {
    if (typeof id !== "string" || !id || [...id].length > 200 || /[\x00-\x1f\x7f-\x9f]/.test(id)) return null;
    const title = typeof label === "string" && label.trim() ? label : id;
    return { id, label: Array.from(title).slice(0, 160).join("") };
  };
  for (const item of models) {
    const clean = sanitize(item);
    if (clean) unique.set(clean.id, clean);
    if (unique.size >= limit) break;
  }
  const pinned = pinnedId?.trim();
  if (pinned && !unique.has(pinned)) {
    const found = models.find((item) => item.id === pinned);
    const clean = sanitize(found ?? { id: pinned, label: pinned });
    if (clean) {
      if (unique.size >= limit) {
        const lastKey = [...unique.keys()].pop();
        if (lastKey) unique.delete(lastKey);
      }
      unique.set(clean.id, clean);
    }
  }
  return [...unique.values()];
}

/**
 * Build a synthetic model option for a disconnected thread so the chip and picker still show
 * the model previously used in the thread (or profile default) along with cached models.
 */
export function buildOfflineModelOption(params: {
  name: string;
  workerModelId?: string;
  threadModelId?: string;
  threadModelLabel?: string;
  defaultModelId?: string;
  knownModels?: KnownAgentModel[];
}) {
  const currentValue = (
    params.workerModelId?.trim()
    || params.threadModelId?.trim()
    || params.defaultModelId?.trim()
    || ""
  );
  const options = (params.knownModels ?? []).map(({ id, label }) => ({ value: id, name: label || id }));
  if (currentValue) {
    const fallbackLabel = currentValue === params.threadModelId?.trim() && params.threadModelLabel?.trim()
      ? params.threadModelLabel.trim()
      : currentValue;
    const existing = options.find((item) => item.value === currentValue);
    if (!existing) {
      options.unshift({ value: currentValue, name: fallbackLabel });
    } else if (existing.name === currentValue && fallbackLabel !== currentValue) {
      existing.name = fallbackLabel;
    }
  }
  return {
    id: "",
    name: params.name,
    category: "model",
    type: "select" as const,
    currentValue,
    options,
  };
}
