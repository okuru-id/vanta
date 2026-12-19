/** Sama dengan workdir ACP, folder relatif dihitung dari home. */
function folderKey(path: string, home: string) {
  const windows = /^[A-Za-z]:[\\/]/.test(home);
  let dir = path.trim();
  if (windows) dir = dir.replace(/\\/g, "/");
  if (!dir.startsWith("/") && !(windows && /^[A-Za-z]:\//.test(dir))) {
    dir = home + "/" + dir.replace(/^~\/*/, "");
  }
  if (windows) dir = dir.replace(/\\/g, "/");
  return dir.split("/").filter(part => part && part !== ".").join("/");
}

export function terminalThread<T extends { id: string; cwd: string; parentId?: string }>(
  threads: T[], selected: string, cwd: string, home: string, available: (id: string) => boolean,
) {
  if (!cwd) return;
  const key = folderKey(cwd, home);
  const matches = threads.filter(thread =>
    !thread.parentId && folderKey(thread.cwd, home) === key && available(thread.id));
  return matches.find(thread => thread.id === selected) ?? matches[0];
}
