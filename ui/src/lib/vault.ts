import { useDb } from "@/lib/db";

export interface VaultEntry {
  id: string;
  name: string;
  kind: string;
  updated: number;
}

export const useVaultEntries = () => useDb<VaultEntry[]>("vanta-vault-index", []);
