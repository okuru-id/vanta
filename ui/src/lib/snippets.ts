import { useDb } from "@/lib/db";

export interface Snippet {
  id: string;
  name: string;
  tag: string;
  command: string;
  favorite: boolean;
}
export const SNIPPETS_KEY = "vanta-snippets";
export const useSnippets = () => useDb<Snippet[]>(SNIPPETS_KEY, []);
