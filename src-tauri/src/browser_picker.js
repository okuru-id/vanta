// Disisipkan ke halaman di browser Vanta (lihat browser.rs). Mode pilih: sorot elemen di bawah
// kursor, klik = kirim info elemen ke Vanta lewat postMessage. Juga melaporkan URL saat berpindah.
(() => {
  if (window.__vantaPicker || window.parent === window) return;
  window.__vantaPicker = true;
  let on = false;
  let cancelKeys = ["Escape"];
  let box = null;
  let tip = null;
  const send = (msg) => window.parent.postMessage({ vanta: true, ...msg }, "*");
  const stop = () => {
    on = false;
    box?.remove();
    tip?.remove();
    box = tip = null;
    document.documentElement.style.cursor = "";
  };
  window.addEventListener("message", (e) => {
    if (e.source !== window.parent || e.data?.vanta !== "pick") return;
    if (e.data.on) {
      on = true;
      cancelKeys = Array.isArray(e.data.cancelKeys) ? e.data.cancelKeys : ["Escape"];
      document.documentElement.style.cursor = "crosshair";
    } else stop();
  });
  window.addEventListener("keydown", (e) => {
    if (!on || e.isComposing || e.getModifierState("AltGraph")) return;
    const key = e.key === " " ? "Space" : e.key.length === 1 ? e.key.toUpperCase() : e.key;
    const binding = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super", key].filter(Boolean).join("+");
    if (cancelKeys.includes(binding)) {
      e.preventDefault();
      stop();
      send({ type: "cancel" });
    }
  }, true);

  // Selektor singkat: id bila ada, selain itu tag + 2 class + nth-of-type, maksimal 5 tingkat.
  const selector = (el) => {
    const parts = [];
    while (el && el.nodeType === 1 && parts.length < 5) {
      if (el.id) {
        parts.unshift(`#${CSS.escape(el.id)}`);
        break;
      }
      let part = el.localName + [...el.classList].slice(0, 2).map((c) => `.${CSS.escape(c)}`).join("");
      const parent = el.parentElement;
      if (parent) {
        const same = [...parent.children].filter((c) => c.localName === el.localName);
        if (same.length > 1) part += `:nth-of-type(${same.indexOf(el) + 1})`;
      }
      parts.unshift(part);
      el = parent;
    }
    return parts.join(" > ");
  };

  // Sorotan ringkas: garis tipis + chip kecil berisi nama elemen dan ukurannya.
  const name = (el) => el.localName + (el.id ? `#${el.id}` : [...el.classList].slice(0, 1).map((c) => `.${c}`).join(""));
  window.addEventListener("mousemove", (e) => {
    if (!on || !(e.target instanceof Element)) return;
    const r = e.target.getBoundingClientRect();
    if (!box) {
      box = document.createElement("div");
      box.style.cssText = "position:fixed;pointer-events:none;z-index:2147483647;outline:1.5px solid #3b82f6;outline-offset:-1px;background:rgba(59,130,246,.08);border-radius:2px";
      tip = document.createElement("div");
      tip.style.cssText = "position:fixed;pointer-events:none;z-index:2147483647;max-width:320px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;padding:1px 6px;border-radius:4px;background:#3b82f6;color:#fff;font:500 11px/16px ui-monospace,SFMono-Regular,Menlo,monospace;box-shadow:0 2px 6px rgba(0,0,0,.25)";
      document.documentElement.append(box, tip);
    }
    Object.assign(box.style, { left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px` });
    tip.textContent = `${name(e.target)}  ${Math.round(r.width)}×${Math.round(r.height)}`;
    const above = r.top >= 20;
    Object.assign(tip.style, { left: `${Math.max(0, Math.min(r.left, innerWidth - tip.offsetWidth))}px`, top: `${above ? r.top - 19 : Math.min(r.bottom + 3, innerHeight - 18)}px` });
  }, true);

  // Pratinjau elemen: DOM → SVG lewat modern-screenshot (font, gambar, ::before/::after ikut).
  // SVG tanpa canvas, jadi aman lintas origin. Gagal/terlalu besar = tanpa pratinjau.
  // Latar yang terlihat di belakang elemen: background pertama yang tidak transparan dari elemen
  // ke atas. Tanpa ini latar pratinjau transparan dan ikut tema Vanta, bukan tema halaman.
  const backdrop = (el) => {
    for (let n = el; n; n = n.parentElement) {
      const bg = getComputedStyle(n).backgroundColor;
      if (bg && bg !== "transparent" && !/rgba\(.*,\s*0\)$/.test(bg)) return bg;
    }
    const scheme = getComputedStyle(document.documentElement).colorScheme;
    const dark = scheme.includes("dark") && (!scheme.includes("light") || matchMedia("(prefers-color-scheme: dark)").matches);
    return dark ? "#121212" : "#fff";
  };
  const snap = async (el) => {
    const r = el.getBoundingClientRect();
    if (!r.width || !r.height || !window.__vantaShot) return "";
    try {
      const cs = getComputedStyle(el);
      const ctx = await window.__vantaShot.createContext(el, { timeout: 3000, backgroundColor: backdrop(el), style: { colorScheme: cs.colorScheme } });
      // modern-screenshot mencatat glyph ::before/::after di bawah font elemen, bukan font
      // pseudo-elemen, jadi font ikon (keenicons, Font Awesome, …) tidak ikut di-embed.
      for (const n of [el, ...el.querySelectorAll("*")]) {
        for (const p of ["::before", "::after"]) {
          const ps = getComputedStyle(n, p);
          const text = ps.content.replace(/^["']|["']$/g, "");
          if (!text || ps.content === "none") continue;
          for (const f of ps.fontFamily.split(",").map((f) => f.trim().replace(/["']/g, "").toLowerCase()).filter(Boolean)) {
            if (!ctx.fontFamilies.has(f)) ctx.fontFamilies.set(f, new Set());
            for (const ch of text) ctx.fontFamilies.get(f).add(ch);
          }
        }
      }
      const url = await window.__vantaShot.domToSvg(ctx);
      return url.length > 3_000_000 ? "" : url;
    } catch {
      return "";
    }
  };

  const block = (e) => {
    if (!on) return;
    e.preventDefault();
    e.stopPropagation();
  };
  window.addEventListener("mousedown", block, true);
  window.addEventListener("mouseup", block, true);
  window.addEventListener("click", async (e) => {
    if (!on || !(e.target instanceof Element)) return;
    block(e);
    const el = e.target;
    const cs = getComputedStyle(el);
    const styles = ["display", "width", "height", "margin", "padding", "gap", "color", "background-color", "font-family", "font-size", "font-weight", "border", "border-radius"]
      .map((k) => `${k}: ${cs.getPropertyValue(k)}`)
      .join("; ");
    stop();
    send({
      type: "pick",
      path: location.pathname + location.search + location.hash,
      selector: selector(el),
      tag: el.localName,
      text: (el.innerText || "").trim().slice(0, 200),
      html: el.outerHTML.slice(0, 800),
      styles,
      image: await snap(el),
    });
  }, true);

  // Perintah dari agent (tool MCP vanta-browser), lewat Vanta.
  const find = (sel) => {
    const el = document.querySelector(sel);
    if (!el) throw new Error(`Elemen tidak ditemukan: ${sel}`);
    return el;
  };
  const visible = (el) => {
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && cs.visibility !== "hidden" && cs.display !== "none";
  };
  const label = (el) =>
    (el.getAttribute("aria-label") || el.innerText || el.value || el.placeholder || el.title || el.getAttribute("alt") || "").trim().replace(/\s+/g, " ").slice(0, 80);
  const commands = {
    snapshot() {
      const interactive = [...document.querySelectorAll("a[href], button, input, textarea, select, [role=button], [role=link], [role=tab], [contenteditable=true]")]
        .filter(visible)
        .slice(0, 150)
        .map((el) => ({ tag: el.localName, type: el.getAttribute("type") || undefined, label: label(el), selector: selector(el) }));
      return { url: location.href, title: document.title, text: (document.body?.innerText || "").slice(0, 12000), interactive };
    },
    html({ selector: sel }) {
      return (sel ? find(sel) : document.body).outerHTML.slice(0, 20000);
    },
    click({ selector: sel }) {
      const el = find(sel);
      el.scrollIntoView({ block: "center" });
      el.click();
      return `Diklik: ${sel}`;
    },
    type({ selector: sel, text, submit }) {
      const el = find(sel);
      el.focus();
      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
      if (el.isContentEditable) el.textContent = text;
      else if (setter) setter.call(el, text);
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      if (submit) {
        el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", bubbles: true }));
        el.form?.requestSubmit();
      }
      return `Diisi: ${sel}`;
    },
    history({ delta }) {
      history.go(delta);
      return "ok";
    },
    async eval({ expression }) {
      const value = await (0, eval)(expression);
      try {
        return JSON.parse(JSON.stringify(value ?? null));
      } catch {
        return String(value);
      }
    },
  };
  window.addEventListener("message", async (e) => {
    if (e.source !== window.parent || e.data?.vanta !== "cmd") return;
    const { id, name, args } = e.data;
    try {
      const fn = commands[name];
      if (!fn) throw new Error(`Perintah tidak dikenal: ${name}`);
      send({ type: "result", id, ok: true, result: await fn(args || {}) });
    } catch (err) {
      send({ type: "result", id, ok: false, result: String(err?.message || err) });
    }
  });

  // Laporkan halaman aktif (termasuk perpindahan rute SPA).
  let last = "";
  const report = () => {
    const now = location.pathname + location.search + location.hash;
    if (now !== last) {
      last = now;
      send({ type: "nav", path: now, title: document.title });
    }
  };
  window.addEventListener("load", report);
  setInterval(report, 500);
})();
