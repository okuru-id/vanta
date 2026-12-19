import { useDb } from "@/lib/db";

export interface VaultEntry {
  id: string;
  name: string;
  kind: string;
  updated: number;
}

export const useVaultEntries = () => useDb<VaultEntry[]>("vanta-vault-index", []);

export type VaultRequest =
  | { name: "vault_add"; args: { name: string; kind?: string } }
  | { name: "vault_delete"; args: { id: string } };
