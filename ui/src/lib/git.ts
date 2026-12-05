/** Ambil baris header branch dari output `git status --porcelain=v1 -b`. */
export function gitBranchHeader(status: string | null | undefined): string {
  if (!status) return "";
  const first = status.split("\n")[0] ?? "";
  if (!first.startsWith("## ")) return "";
  return first.slice(3).replace(/^(?:No commits yet on |Initial commit on )/, "").trim();
}

/** Ambil nama branch ringkas tanpa upstream (`...origin/main [ahead 1]`). */
export function gitBranchName(status: string | null | undefined): string {
  const header = gitBranchHeader(status);
  if (!header) return "";
  const upstream = header.indexOf("...");
  return upstream >= 0 ? header.slice(0, upstream) : header;
}
