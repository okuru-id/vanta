"use strict";

const el = (id) => document.getElementById(id);
let token = "";
let thread = null;
let generation = 0;
let pending = false;
let loading = false;
let currentProposal = null;
let currentCancel = null;
let rendered = {};
let timer;

const notice = (text) => { el("notice").textContent = text; };
function apiError(status) {
  switch (status) {
    case 401: return "Sesi atau kode pairing sudah tidak berlaku. Buat QR baru di Vanta.";
    case 403: return "Akses hanya lewat Tailscale Serve privat. Pastikan kedua perangkat terhubung ke tailnet.";
    case 404: return "Akses HP tidak aktif atau URL keliru.";
    default: return "Vanta tidak merespons. Periksa koneksi dan segarkan sebelum mencoba lagi.";
  }
}
function clearSession(message) {
  token = "";
  generation++;
  thread = null;
  currentProposal = null;
  currentCancel = null;
  rendered = {};
  clearTimeout(timer);
  ["list", "detail", "logout"].forEach(id => { el(id).hidden = true; });
  ["threads", "messages", "tasks", "workers"].forEach(id => el(id).replaceChildren());
  el("message").value = "";
  notice(message);
}
async function rpc(path, payload) {
  const headers = { "Content-Type": "application/json" };
  if (token) headers.Authorization = "Bearer " + token;
  let res;
  const requestToken = token;
  const controller = new AbortController();
  const abort = setTimeout(() => controller.abort(), 8000);
  try {
    res = await fetch(path, {
      method: "POST", headers, body: JSON.stringify(payload),
      cache: "no-store", credentials: "omit", redirect: "error", signal: controller.signal,
    });
  } catch {
    throw new Error(apiError(503));
  } finally { clearTimeout(abort); }
  if (!res.ok) {
    const message = apiError(res.status);
    if (res.status === 401 && requestToken && requestToken === token) clearSession(message);
    throw new Error(message);
  }
  const data = await res.json();
  if (data.error) throw new Error(data.error);
  return data;
}
const call = (action, extra = {}) => rpc("/action", { action, ...extra });

function node(tag, text) {
  const n = document.createElement(tag);
  n.textContent = text;
  return n;
}
function renderRows(id, data, build) {
  const key = JSON.stringify(data);
  if (rendered[id] === key) return;
  rendered[id] = key;
  el(id).replaceChildren(...data.map(build));
}
function showThreads(data) {
  if (!data.threads.length) notice("Belum ada thread yang dibagikan. Pilih thread di Preferensi → Akses HP di Vanta.");
  renderRows("threads", data.threads, item => {
    const button = node("button", "");
    button.append(node("strong", item.title), node("small", item.status));
    button.onclick = () => view(item.id);
    const li = node("li", "");
    li.append(button);
    return li;
  });
}
function showThread(data) {
  el("thread-title").textContent = data.title;
  el("thread-status").textContent = data.status;
  currentProposal = data.proposal?.id ?? null;
  currentCancel = data.cancelId ?? null;
  el("proposal").hidden = !currentProposal;
  renderRows("tasks", data.proposal?.tasks ?? [], task => {
    const li = node("li", "");
    const content = node("p", task.task);
    li.append(node("strong", task.worker), content);
    return li;
  });
  renderRows("messages", data.messages, message => {
    const li = node("li", "");
    li.append(node("small", message.role === "user" ? "Kamu" : "Agent"), node("p", message.text));
    return li;
  });
  renderRows("workers", data.workers ?? [], worker => node("li", worker.name + " · " + worker.status));
  el("composer").hidden = !data.canReply;
  el("cancel").hidden = !currentCancel;
}
function schedule(ms = 4500) {
  clearTimeout(timer);
  if (token && !document.hidden) timer = setTimeout(() => void refresh(), ms);
}
async function refresh() {
  if (!token || document.hidden || pending) return;
  if (loading) { schedule(200); return; }
  const mine = generation;
  loading = true;
  try {
    const data = await (thread ? call("read", { thread }) : call("list"));
    if (mine !== generation) return;
    notice("");
    if (thread) showThread(data); else showThreads(data);
  } catch (e) {
    if (mine === generation) {
      notice(e.message);
      if (thread) {
        for (const key of ["messages", "tasks", "workers"]) { delete rendered[key]; el(key).replaceChildren(); }
        for (const key of ["composer", "proposal", "cancel"]) el(key).hidden = true;
        currentProposal = null;
        currentCancel = null;
      } else {
        delete rendered.threads;
        el("threads").replaceChildren();
      }
    }
  } finally { loading = false; schedule(mine === generation ? 4500 : 20); }
}
function view(id) {
  if (pending) return;
  generation++;
  thread = id;
  rendered = {};
  currentProposal = null;
  currentCancel = null;
  ["messages", "workers", "tasks", "thread-title", "thread-status"].forEach(key => el(key).replaceChildren());
  el("message").value = "";
  el("list").hidden = !!id;
  el("detail").hidden = !id;
  el("logout").hidden = false;
  el("composer").hidden = true;
  el("proposal").hidden = true;
  el("cancel").hidden = true;
  notice("Memuat…");
  scrollTo(0, 0);
  void refresh();
}
async function act(action, payload, after) {
  if (pending || !thread || !token) return;
  pending = true;
  generation++;
  const controls = [...el("detail").querySelectorAll("button"), el("logout")];
  controls.forEach(button => { button.disabled = true; });
  try {
    await call(action, { thread, ...payload });
    after?.();
    notice("Permintaan diterima.");
  } catch (e) { notice(e.message); }
  finally {
    pending = false;
    controls.forEach(button => { button.disabled = false; });
    schedule(700);
  }
}
el("back").onclick = () => view(null);
el("refresh").onclick = () => void refresh();
el("approve").onclick = () => { if (currentProposal) void act("approve", { proposal: currentProposal }); };
el("reject").onclick = () => { if (currentProposal) void act("reject", { proposal: currentProposal }); };
el("cancel").onclick = () => { if (currentCancel) void act("cancel", { operation: currentCancel }); };
el("composer").onsubmit = (event) => {
  event.preventDefault();
  const text = el("message").value.trim();
  if (text.startsWith("/")) { notice("Hanya pesan teks, bukan perintah slash."); return; }
  if (text) void act("reply", { text }, () => { el("message").value = ""; });
};
el("logout").onclick = async () => {
  if (pending) return;
  try { await rpc("/disconnect", {}); clearSession("HP diputuskan."); }
  catch { clearSession("Panel ditutup. Matikan Akses HP di desktop untuk mencabut sesi bila koneksi terputus."); }
};
document.addEventListener("visibilitychange", () => {
  if (document.hidden) clearTimeout(timer);
  else if (token) void refresh();
});
addEventListener("pageshow", event => {
  if (event.persisted) clearSession("Pindai QR baru di Vanta untuk membuka kembali akses.");
});

(async () => {
  const code = new URLSearchParams(location.hash.slice(1)).get("pair");
  history.replaceState(null, "", "/");
  if (!code) { clearSession("Pindai kode QR dari Preferensi → Akses HP di Vanta untuk memulai."); return; }
  notice("Memasangkan HP…");
  try {
    ({ token } = await rpc("/pair", { code }));
    view(null);
  } catch (e) { clearSession(e.message); }
})();
