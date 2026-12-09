// Disisipkan ke halaman di browser Vanta (lihat browser.rs). Mode pointing (dari Vanta):
// select = klik satu elemen; region = seret kotak; draw = coretan bebas di atas halaman;
// erase = klik anotasi (coretan/kotak) untuk menghapusnya. Hasil dikirim ke Vanta lewat
// postMessage. Juga melaporkan URL saat berpindah.
(() => {
  if (window.__vantaPicker || window.parent === window) return;
  window.__vantaPicker = true;
  let on = false;
  let mode = "select";
  let cancelKeys = ["Escape"];
  let box = null;
  let tip = null;
  const send = (msg) => window.parent.postMessage({ vanta: true, ...msg }, "*");
  const stop = () => {
    on = false;
    box?.remove();
    tip?.remove();
    box = tip = null;
    dragBox?.remove();
    dragBox = null;
    drawing = null;
    dragStart = null;
    document.documentElement.style.cursor = "";
  };
  // Bersihkan semua overlay anotasi (dipanggil Vanta saat panel/browser ditutup lewat mode off
  // dari togglePick yang menonaktifkan titik; lihat clearAll di bawah).
  const clearAnnotations = () => {
    canvas?.remove();
    canvas = canvasCtx = null;
    eraserEls.forEach((el) => el.remove());
    eraserEls.length = 0;
    strokes.length = 0;
    regions.length = 0;
    drawing = null;
  };
  const MODES = ["select", "region", "draw", "erase"];
  window.addEventListener("message", (e) => {
    if (e.source !== window.parent || e.data?.vanta !== "pick") return;
    if (e.data.on) {
      on = true;
      mode = MODES.includes(e.data.mode) ? e.data.mode : "select";
      cancelKeys = Array.isArray(e.data.cancelKeys) ? e.data.cancelKeys : ["Escape"];
      document.documentElement.style.cursor = mode === "erase" ? "pointer" : mode === "draw" ? "crosshair" : mode === "region" ? "crosshair" : "crosshair";
      if (mode === "draw") ensureCanvas();
      if (mode === "erase") showEraserTargets();
      // Canvas coretan dipertahankan antar-mode pointing (draw -> erase); dibersihkan
      // hanya saat mode pointing dimatikan total (on:false di atas).
    } else clearAnnotations(), stop();
  });
  window.addEventListener("keydown", (e) => {
    if (!on || e.isComposing || e.getModifierState("AltGraph")) return;
    const key = e.key === " " ? "Space" : e.key.length === 1 ? e.key.toUpperCase() : e.key;
    const binding = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super", key].filter(Boolean).join("+");
    if (cancelKeys.includes(binding)) {
      e.preventDefault();
      clearAnnotations();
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
  // Hanya mode select; region/draw/erase punya overlay sendiri.
  const name = (el) => el.localName + (el.id ? `#${el.id}` : [...el.classList].slice(0, 1).map((c) => `.${c}`).join(""));
  window.addEventListener("mousemove", (e) => {
    if (!on || mode !== "select" || !(e.target instanceof Element)) {
      box?.remove(); tip?.remove(); box = tip = null;
      return;
    }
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
  // Preview draw: screenshot body ke canvas (domToCanvas), crop ke rect coretan (+margin),
  // lalu komposisikan coretan overlay di atasnya. Crop SVG viewBox tidak dipakai: domToSvg
  // membungkus screenshot sebagai satu <image>, sehingga viewBox halaman tidak sejajar konten.
  const drawPreview = async (rect, pad = 16) => {
    try {
      const dpr = Math.min(2, devicePixelRatio || 1);
      const x = Math.max(0, rect.x - pad), y = Math.max(0, rect.y - pad);
      const w = Math.min(innerWidth - x, rect.width + pad * 2), h = Math.min(innerHeight - y, rect.height + pad * 2);
      if (w <= 0 || h <= 0) return "";
      const out = document.createElement("canvas");
      out.width = Math.round(w * dpr); out.height = Math.round(h * dpr);
      const octx = out.getContext("2d");
      let drawn = false;
      if (window.__vantaShot?.domToCanvas) {
        const ctx = await window.__vantaShot.createContext(document.body, { timeout: 3000 });
        const pageCanvas = await window.__vantaShot.domToCanvas(ctx);
        const br = document.body.getBoundingClientRect();
        const sx = pageCanvas.width / (br.width || pageCanvas.width);
        const sy = pageCanvas.height / (br.height || pageCanvas.height);
        octx.drawImage(pageCanvas, (x - br.left) * sx, (y - br.top) * sy, w * sx, h * sy, 0, 0, out.width, out.height);
        drawn = true;
      }
      if (!drawn) {
        octx.fillStyle = backdrop(document.body);
        octx.fillRect(0, 0, out.width, out.height);
      }
      if (canvas) octx.drawImage(canvas, x * dpr, y * dpr, w * dpr, h * dpr, 0, 0, out.width, out.height);
      return out.toDataURL("image/png");
    } catch { return ""; }
  };

  const block = (e) => {
    if (!on) return;
    e.preventDefault();
    e.stopPropagation();
  };
  window.addEventListener("mousedown", block, true);
  window.addEventListener("mouseup", block, true);

  // --- Region (seret kotak) & Draw (coretan bebas di atas halaman) & Erase ---
  let dragBox = null;
  let dragStart = null;
  let canvas = null;
  let canvasCtx = null;
  const strokes = []; // {points:[{x,y}], rect:{x,y,width,height}}
  let drawing = null; // stroke yang sedang digambar
  const regions = []; // {rect, el}
  const eraserEls = []; // elemen overlay anotasi untuk mode erase (klik target)
  const strokeColor = "#ef4444";
  const ensureCanvas = () => {
    if (canvas) return;
    canvas = document.createElement("canvas");
    canvas.dataset.vantaAnnot = "draw";
    canvas.style.cssText = `position:fixed;inset:0;width:${innerWidth}px;height:${innerHeight}px;z-index:2147483646;pointer-events:none`;
    const dpr = Math.min(2, devicePixelRatio || 1);
    canvas.width = innerWidth * dpr;
    canvas.height = innerHeight * dpr;
    canvasCtx = canvas.getContext("2d");
    canvasCtx.scale(dpr, dpr);
    canvasCtx.strokeStyle = strokeColor;
    canvasCtx.lineWidth = 2.5;
    canvasCtx.lineCap = "round";
    canvasCtx.lineJoin = "round";
    document.documentElement.append(canvas);
    // Gambar ulang anotasi yang masih ada setelah canvas dibuat ulang (mis. resize layar).
    for (const s of strokes) drawStroke(s);
  };
  const drawStroke = (s) => {
    if (!canvasCtx || !s.points.length) return;
    canvasCtx.beginPath();
    canvasCtx.moveTo(s.points[0].x, s.points[0].y);
    for (const p of s.points.slice(1)) canvasCtx.lineTo(p.x, p.y);
    canvasCtx.stroke();
  };
  const redrawStrokes = () => {
    if (!canvasCtx) return;
    canvasCtx.clearRect(0, 0, innerWidth, innerHeight);
    for (const s of strokes) drawStroke(s);
    if (drawing) drawStroke(drawing);
  };
  const styleFor = (el) => {
    const cs = getComputedStyle(el);
    return ["display", "width", "height", "margin", "padding", "gap", "color", "background-color", "font-family", "font-size", "font-weight", "border", "border-radius"]
      .map((k) => `${k}: ${cs.getPropertyValue(k)}`)
      .join("; ");
  };
  const infoFor = (el, kind, rect) => ({
    type: "pick",
    kind,
    path: location.pathname + location.search + location.hash,
    selector: el ? selector(el) : "",
    tag: el ? el.localName : "",
    text: el ? (el.innerText || "").trim().slice(0, 200) : "",
    html: el ? el.outerHTML.slice(0, 800) : "",
    styles: el ? styleFor(el) : "",
    rect: rect ? { x: Math.round(rect.x), y: Math.round(rect.y), width: Math.round(rect.width), height: Math.round(rect.height) } : undefined,
  });
  // Elemen terkecil yang sepenuhnya memuat kotak region (untuk selector yang bermakna).
  const containingEl = (rect) => {
    let best = null;
    let bestArea = Infinity;
    for (const el of document.querySelectorAll("body *")) {
      const r = el.getBoundingClientRect();
      if (!r.width || !r.height || r.width < rect.width || r.height < rect.height) continue;
      if (r.left <= rect.x + 1 && r.top <= rect.y + 1 && r.right >= rect.x + rect.width - 1 && r.bottom >= rect.y + rect.height - 1) {
        const area = r.width * r.height;
        if (area < bestArea) { bestArea = area; best = el; }
      }
    }
    return best || document.body;
  };
  const hitStroke = (x, y) => {
    for (let i = strokes.length - 1; i >= 0; i--) {
      const s = strokes[i];
      if (s.points.some((p) => Math.hypot(p.x - x, p.y - y) <= 8)) return i;
    }
    return -1;
  };
  const hitRegion = (x, y) => regions.findIndex((r) => x >= r.rect.x && x <= r.rect.x + r.rect.width && y >= r.rect.y && y <= r.rect.y + r.rect.height);
  const showEraserTargets = () => {
    eraserEls.forEach((el) => el.remove());
    eraserEls.length = 0;
    for (const r of regions) {
      const d = document.createElement("div");
      d.dataset.vantaRegion = "1";
      d.style.cssText = `position:fixed;left:${r.rect.x}px;top:${r.rect.y}px;width:${r.rect.width}px;height:${r.rect.height}px;z-index:2147483646;outline:1.5px dashed #3b82f6;outline-offset:-1px;background:rgba(59,130,246,.08);cursor:pointer`;
      d.addEventListener("click", (e) => {
        e.preventDefault(); e.stopPropagation();
        const i = regions.indexOf(r);
        if (i >= 0) regions.splice(i, 1);
        d.remove();
        send({ type: "pick", kind: "region", path: location.pathname + location.search + location.hash, selector: r.el ? selector(r.el) : "", tag: r.el ? r.el.localName : "", text: "", html: "", styles: "", rect: r.rect, erased: true });
      }, true);
      document.documentElement.append(d);
      eraserEls.push(d);
    }
  };
  window.addEventListener("mousedown", (e) => {
    if (!on || (mode !== "region" && mode !== "draw")) return;
    block(e);
    dragStart = { x: e.clientX, y: e.clientY };
    if (mode === "draw") {
      ensureCanvas();
      drawing = { points: [{ x: e.clientX, y: e.clientY }], rect: null };
    } else {
      dragBox?.remove();
      dragBox = document.createElement("div");
      dragBox.style.cssText = "position:fixed;z-index:2147483647;pointer-events:none;outline:1.5px solid #3b82f6;outline-offset:-1px;background:rgba(59,130,246,.08);border-radius:2px";
      document.documentElement.append(dragBox);
    }
  }, true);
  window.addEventListener("mousemove", (e) => {
    if (!on || !dragStart) return;
    if (mode === "draw" && drawing) {
      drawing.points.push({ x: e.clientX, y: e.clientY });
      redrawStrokes();
    } else if (mode === "region" && dragBox) {
      const x = Math.min(dragStart.x, e.clientX), y = Math.min(dragStart.y, e.clientY);
      Object.assign(dragBox.style, { left: `${x}px`, top: `${y}px`, width: `${Math.abs(e.clientX - dragStart.x)}px`, height: `${Math.abs(e.clientY - dragStart.y)}px` });
    }
  }, true);
  window.addEventListener("mouseup", async (e) => {
    if (!on || !dragStart) return;
    const start = dragStart;
    dragStart = null;
    if (mode === "draw") {
      const stroke = drawing;
      drawing = null;
      if (!stroke || stroke.points.length < 2) { redrawStrokes(); return; }
      const xs = stroke.points.map((p) => p.x), ys = stroke.points.map((p) => p.y);
      stroke.rect = { x: Math.min(...xs), y: Math.min(...ys), width: Math.max(...xs) - Math.min(...xs), height: Math.max(...ys) - Math.min(...ys) };
      strokes.push(stroke);
      // Mode tetap aktif: pengguna bisa menggambar/coretyan lagi atau beralih ke erase.
      // Vanta menonaktifkan mode (pesan on:false) setelah pick diterima bila perlu.
      const centerEl = e.target instanceof Element ? document.elementFromPoint(stroke.rect.x + stroke.rect.width / 2, stroke.rect.y + stroke.rect.height / 2) : null;
      // Preview hanya area coretan (+margin), bukan satu halaman: screenshot body ke canvas,
      // crop ke rect coretan, komposisikan coretan di atasnya (lihat drawPreview).
      let image = await drawPreview(stroke.rect, 16);
      // Validasi hasil: gambar yang gagal dimuat tidak boleh lolos ke chip.
      if (image) {
        image = await new Promise((resolve) => {
          const probe = new Image();
          const done = (v) => resolve(v);
          probe.onload = () => done(image);
          probe.onerror = () => done("");
          probe.src = image;
        });
      }
      send({ ...infoFor(centerEl instanceof Element ? centerEl : document.body, "draw", stroke.rect), image });
      return;
    }
    if (mode === "region") {
      const rect = { x: Math.min(start.x, e.clientX), y: Math.min(start.y, e.clientY), width: Math.abs(e.clientX - start.x), height: Math.abs(e.clientY - start.y) };
      dragBox?.remove(); dragBox = null;
      if (rect.width < 8 || rect.height < 8) return;
      const el = containingEl(rect);
      regions.push({ rect, el });
      send({ ...infoFor(el, "region", rect), image: await snap(el) });
    }
  }, true);
  window.addEventListener("click", (e) => {
    if (!on || mode !== "erase") return;
    block(e);
    const i = hitStroke(e.clientX, e.clientY);
    if (i >= 0) {
      const [s] = strokes.splice(i, 1);
      redactRedraw();
      send({ ...infoFor(document.body, "draw", s.rect), erased: true });
      return;
    }
    const j = hitRegion(e.clientX, e.clientY);
    if (j >= 0) {
      const [r] = regions.splice(j, 1);
      showEraserTargets();
      send({ ...infoFor(r.el, "region", r.rect), erased: true });
    }
  }, true);
  const redactRedraw = () => redrawStrokes();
  // Mode erase dimulai: tampilkan target kotak wilayah agar bisa diklik.
  const origMessage = null;
  window.addEventListener("resize", () => { if (on && mode === "draw") { const old = canvas; canvas = null; old?.remove(); ensureCanvas(); redrawStrokes(); } });
  window.addEventListener("click", async (e) => {
    if (!on || mode !== "select" || !(e.target instanceof Element)) return;
    block(e);
    const el = e.target;
    const cs = getComputedStyle(el);
    const styles = ["display", "width", "height", "margin", "padding", "gap", "color", "background-color", "font-family", "font-size", "font-weight", "border", "border-radius"]
      .map((k) => `${k}: ${cs.getPropertyValue(k)}`)
      .join("; ");
    stop();
    send({
      type: "pick",
      kind: "select",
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
