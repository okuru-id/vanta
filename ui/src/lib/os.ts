// User agent webview selalu memuat nama OS-nya.
export const isMac = navigator.userAgent.includes("Macintosh");
export const isLinux = !isMac && !navigator.userAgent.includes("Windows");
