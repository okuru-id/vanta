// User agent webview selalu memuat nama OS-nya.
const ua = typeof navigator === "undefined" ? "" : navigator.userAgent;
export const isMac = ua.includes("Macintosh");
export const isWindows = ua.includes("Windows");
export const isLinux = !isMac && !isWindows;
