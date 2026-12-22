// Disisipkan ke halaman di browser Vanta (baik native child WebView lewat browser_webview.rs
// maupun iframe proxy lewat browser.rs).
// - Menangkap log console (error/warn/log/exception) dan network (fetch/XHR) sejak awal halaman.
// - Menyediakan mode pointing: select, region, draw, erase.
// - Menyediakan perintah otomasi agent dengan ref ringkas (@e1, @e2, ...) ala agent-browser.
(() => {
  const bridgeKey = typeof __vantaBridgeKey === "string" ? __vantaBridgeKey : null;
  const nativeMode = !!bridgeKey;
  if (nativeMode) {
    if (window[bridgeKey]) return;
  } else {
    if (window.__vantaPicker || window.parent === window) return;
    window.__vantaPicker = true;
  }

  // Font menu bisa dimuat setelah font awal, termasuk saat navigasi SPA.
  // Tunggu satu frame agar perubahan CSS memicu pemuatan font sebelum
  // membaca ready, lalu beri komponen waktu untuk memasang listener resize.
  if (document.fonts) {
    let pending = false;
    const refreshLayout = () => {
      if (pending) return;
      pending = true;
      requestAnimationFrame(async () => {
        await document.fonts.ready;
        requestAnimationFrame(() => {
          pending = false;
          if (document.fonts.status === "loading") return refreshLayout();
          window.dispatchEvent(new Event("resize"));
        });
      });
    };
    document.fonts.addEventListener("loading", refreshLayout);
    window.addEventListener("load", refreshLayout, { once: true });
  }

  const shotLib = () => (typeof __vantaShotMod !== "undefined" && __vantaShotMod) || window.__vantaShot || null;

  // --- Capture console & network sejak t=0 (sebelum skrip halaman berjalan) ---
  const MAX_BUFFER = 200;
  const consoleLogs = [];
  const networkLogs = [];
  // Waktu mulai request yang belum selesai, dipakai settle().
  const inflight = new Set();
  const track = () => {
    const entry = { started: Date.now() };
    inflight.add(entry);
    return () => inflight.delete(entry);
  };
  let leavingAt = 0;
  window.addEventListener("beforeunload", () => { leavingAt = Date.now(); });
  const pushRing = (arr, item) => {
    arr.push(item);
    if (arr.length > MAX_BUFFER) arr.splice(0, arr.length - MAX_BUFFER);
  };
  const fmtArg = (v) => {
    if (v instanceof Error) return v.stack || `${v.name}: ${v.message}`;
    if (typeof v === "string") return v;
    try {
      return JSON.stringify(v);
    } catch {
      return String(v);
    }
  };

  for (const level of ["error", "warn", "info", "log"]) {
    const orig = console[level];
    if (typeof orig !== "function") continue;
    console[level] = function (...args) {
      try {
        pushRing(consoleLogs, {
          time: Date.now(),
          level,
          text: args.map(fmtArg).join(" ").slice(0, 1200),
        });
      } catch {}
      return orig.apply(this, args);
    };
  }
  window.addEventListener("error", (e) => {
    const loc = e.filename ? ` (${e.filename}:${e.lineno}:${e.colno})` : "";
    const detail = e.error?.stack || `${e.message || "Uncaught error"}${loc}`;
    pushRing(consoleLogs, { time: Date.now(), level: "error", text: String(detail).slice(0, 1200) });
  });
  window.addEventListener("unhandledrejection", (e) => {
    const reason = e.reason;
    const detail = reason instanceof Error ? (reason.stack || reason.message) : fmtArg(reason);
    pushRing(consoleLogs, { time: Date.now(), level: "error", text: `UnhandledRejection: ${detail}`.slice(0, 1200) });
  });

  // Intercept fetch
  if (typeof window.fetch === "function") {
    const origFetch = window.fetch.bind(window);
    window.fetch = function (input, init) {
      const started = Date.now();
      const method = ((init && init.method) || (input instanceof Request ? input.method : "GET") || "GET").toUpperCase();
      const url = typeof input === "string" ? input : (input instanceof Request ? input.url : String(input));
      const done = track();
      return origFetch(input, init).then(
        (res) => {
          done();
          pushRing(networkLogs, {
            time: started,
            method,
            url: url.slice(0, 500),
            status: res.status,
            ok: res.ok,
            durationMs: Date.now() - started,
          });
          return res;
        },
        (err) => {
          done();
          pushRing(networkLogs, {
            time: started,
            method,
            url: url.slice(0, 500),
            status: 0,
            ok: false,
            durationMs: Date.now() - started,
            error: String(err?.message || err).slice(0, 300),
          });
          throw err;
        },
      );
    };
  }

  // Intercept XMLHttpRequest
  if (typeof XMLHttpRequest === "function") {
    const origOpen = XMLHttpRequest.prototype.open;
    const origSend = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function (method, url, ...rest) {
      this.__vantaNet = { method: String(method || "GET").toUpperCase(), url: String(url || "") };
      return origOpen.call(this, method, url, ...rest);
    };
    XMLHttpRequest.prototype.send = function (...args) {
      const meta = this.__vantaNet;
      if (meta) {
        const started = Date.now();
        const record = (failed) => {
          pushRing(networkLogs, {
            time: started,
            method: meta.method,
            url: meta.url.slice(0, 500),
            status: this.status || 0,
            ok: !failed && this.status >= 200 && this.status < 400,
            durationMs: Date.now() - started,
            ...(failed ? { error: "XHR network error" } : {}),
          });
        };
        this.addEventListener("loadend", track(), { once: true });
        this.addEventListener("load", () => record(false), { once: true });
        this.addEventListener("error", () => record(true), { once: true });
        this.addEventListener("timeout", () => record(true), { once: true });
      }
      return origSend.apply(this, args);
    };
  }

  // --- Antrian event untuk native WebView (diambil oleh Rust/UI saat mode pick aktif) ---
  const queuedEvents = [];
  const send = (msg) => {
    if (nativeMode) {
      if (msg.type === "draw-state") {
        const idx = queuedEvents.findIndex((e) => e.type === "draw-state");
        if (idx >= 0) queuedEvents.splice(idx, 1);
        queuedEvents.push(msg);
      } else if (msg.type === "pick" || msg.type === "cancel" || msg.type === "zoom") {
        queuedEvents.push(msg);
        if (queuedEvents.length > 50) queuedEvents.shift();
      }
    } else {
      window.parent.postMessage({ vanta: true, ...msg }, "*");
    }
  };

  // --- Mode pointing: select, region, draw, erase ---
  let on = false;
  let mode = "select";
  const DRAW_SHAPES = ["freehand", "arrow", "rect", "ellipse", "line"];
  let drawShape = "freehand";
  let cancelKeys = ["Escape"];
  let box = null;
  let tip = null;
  let dragBox = null;
  let dragStart = null;
  let canvas = null;
  let canvasCtx = null;
  const strokes = [];
  let drawing = null;
  const regions = [];
  const eraserEls = [];
  const strokeColor = "#ef4444";

  const emitDrawState = () => {
    send({ type: "draw-state", count: strokes.length, shape: drawShape });
  };

  const stop = () => {
    on = false;
    box?.remove();
    tip?.remove();
    box = tip = null;
    dragBox?.remove();
    dragBox = null;
    drawing = null;
    dragStart = null;
    if (document.documentElement) document.documentElement.style.cursor = "";
  };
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

  const setPickMode = (nextMode, keys) => {
    if (nextMode && MODES.includes(nextMode)) {
      on = true;
      mode = nextMode;
      cancelKeys = Array.isArray(keys) && keys.length ? keys : ["Escape"];
      box?.remove(); tip?.remove(); box = tip = null;
      dragBox?.remove(); dragBox = null;
      if (mode !== "erase") {
        eraserEls.forEach((el) => el.remove());
        eraserEls.length = 0;
      }
      if (document.documentElement) {
        document.documentElement.style.cursor = mode === "erase" ? "pointer" : "crosshair";
      }
      if (mode === "draw") ensureCanvas();
      if (mode === "erase") {
        if (strokes.length) ensureCanvas();
        showEraserTargets();
      }
      emitDrawState();
    } else {
      clearAnnotations();
      stop();
      emitDrawState();
    }
  };

  if (!nativeMode) {
    window.addEventListener("message", (e) => {
      if (e.source !== window.parent || e.data?.vanta !== "pick") return;
      if (e.data.on) setPickMode(e.data.mode || "select", e.data.cancelKeys);
      else setPickMode(null);
    });
  }

  // Zoom halaman: Ctrl + roda mouse / Ctrl +, -, 0. Native WebView tidak punya zoom bawaan.
  const zoomStep = (dir) => send({ type: "zoom", dir });
  window.addEventListener("wheel", (e) => {
    if (!e.ctrlKey || !e.deltaY) return;
    e.preventDefault();
    zoomStep(e.deltaY < 0 ? 1 : -1);
  }, { passive: false, capture: true });
  window.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const dir = e.key === "+" || e.key === "=" ? 1 : e.key === "-" || e.key === "_" ? -1 : e.key === "0" ? 0 : null;
    if (dir === null) return;
    e.preventDefault();
    zoomStep(dir);
  }, true);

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

  const name = (el) => el.localName + (el.id ? `#${el.id}` : [...el.classList].slice(0, 1).map((c) => `.${c}`).join(""));
  // Overlay hover di Shadow DOM (host dipasang sekali) agar DOM halaman tidak berubah tiap gerakan mouse,
  // yang bisa menutup dropdown/popup milik halaman.
  let overlayHost = null;
  const overlayRoot = () => {
    if (!overlayHost || !overlayHost.isConnected) {
      overlayHost = document.createElement("div");
      overlayHost.style.cssText = "all:initial;position:fixed;left:0;top:0;width:0;height:0;pointer-events:none;z-index:2147483647";
      overlayHost.attachShadow({ mode: "open" });
      document.documentElement.append(overlayHost);
    }
    return overlayHost.shadowRoot;
  };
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
      overlayRoot().append(box, tip);
    }
    Object.assign(box.style, { left: `${r.left}px`, top: `${r.top}px`, width: `${r.width}px`, height: `${r.height}px` });
    tip.textContent = `${name(e.target)}  ${Math.round(r.width)}×${Math.round(r.height)}`;
    const above = r.top >= 20;
    Object.assign(tip.style, { left: `${Math.max(0, Math.min(r.left, innerWidth - tip.offsetWidth))}px`, top: `${above ? r.top - 19 : Math.min(r.bottom + 3, innerHeight - 18)}px` });
  }, true);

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
    const shot = shotLib();
    const r = el.getBoundingClientRect();
    if (!r.width || !r.height || !shot) return "";
    try {
      const cs = getComputedStyle(el);
      const ctx = await shot.createContext(el, { timeout: 3000, backgroundColor: backdrop(el), style: { colorScheme: cs.colorScheme } });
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
      const url = await shot.domToSvg(ctx);
      return url.length > 3_000_000 ? "" : url;
    } catch {
      return "";
    }
  };

  const captureRect = async (rect, pad = 0, includeCanvas = false) => {
    try {
      const shot = shotLib();
      const dpr = Math.min(2, devicePixelRatio || 1);
      const x = Math.max(0, Math.floor(rect.x - pad));
      const y = Math.max(0, Math.floor(rect.y - pad));
      const w = Math.min(innerWidth - x, Math.ceil(rect.width + pad * 2));
      const h = Math.min(innerHeight - y, Math.ceil(rect.height + pad * 2));
      if (w <= 0 || h <= 0) return "";
      const out = document.createElement("canvas");
      out.width = Math.max(1, Math.round(w * dpr));
      out.height = Math.max(1, Math.round(h * dpr));
      const octx = out.getContext("2d");
      if (!octx) return "";
      octx.fillStyle = backdrop(document.body);
      octx.fillRect(0, 0, out.width, out.height);

      // Sembunyikan overlay picker sementara agar tidak ikut terpotret saat memotret DOM.
      const hidden = [];
      const hideEl = (el) => {
        if (!el) return;
        hidden.push([el, el.style.visibility]);
        el.style.visibility = "hidden";
      };
      hideEl(box);
      hideEl(tip);
      hideEl(dragBox);
      for (const el of eraserEls) hideEl(el);
      if (canvas) hideEl(canvas);
      try {
        if (shot?.domToCanvas) {
          const ctx = await shot.createContext(document.body, { timeout: 3500, backgroundColor: backdrop(document.body) });
          const pageCanvas = await shot.domToCanvas(ctx);
          const br = document.body.getBoundingClientRect();
          const sx = pageCanvas.width / (br.width || pageCanvas.width);
          const sy = pageCanvas.height / (br.height || pageCanvas.height);
          const srcX = (x - br.left) * sx;
          const srcY = (y - br.top) * sy;
          const srcW = w * sx;
          const srcH = h * sy;
          octx.drawImage(pageCanvas, srcX, srcY, srcW, srcH, 0, 0, out.width, out.height);
        }
      } finally {
        for (const [el, prev] of hidden) el.style.visibility = prev;
      }

      if (includeCanvas && canvas) {
        const csx = canvas.width / Math.max(1, innerWidth);
        const csy = canvas.height / Math.max(1, innerHeight);
        octx.drawImage(canvas, x * csx, y * csy, w * csx, h * csy, 0, 0, out.width, out.height);
      }
      return out.toDataURL("image/png");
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
    canvasCtx.fillStyle = "rgba(239, 68, 68, 0.06)";
    canvasCtx.lineWidth = 2.5;
    canvasCtx.lineCap = "round";
    canvasCtx.lineJoin = "round";
    document.documentElement.append(canvas);
    for (const s of strokes) drawStroke(s);
  };

  const constrainEnd = (shape, start, end, shiftKey) => {
    if (!shiftKey) return end;
    const dx = end.x - start.x;
    const dy = end.y - start.y;
    if (shape === "rect" || shape === "ellipse") {
      const size = Math.max(Math.abs(dx), Math.abs(dy));
      return { x: start.x + Math.sign(dx || 1) * size, y: start.y + Math.sign(dy || 1) * size };
    }
    if (shape === "line" || shape === "arrow") {
      const len = Math.hypot(dx, dy);
      const angle = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
      return { x: start.x + Math.cos(angle) * len, y: start.y + Math.sin(angle) * len };
    }
    return end;
  };

  const shapeBounds = (s) => {
    if (s.shape === "freehand" || !s.shape) {
      const xs = s.points.map((p) => p.x);
      const ys = s.points.map((p) => p.y);
      const minX = Math.min(...xs), minY = Math.min(...ys);
      const maxX = Math.max(...xs), maxY = Math.max(...ys);
      return { x: minX, y: minY, width: Math.max(1, maxX - minX), height: Math.max(1, maxY - minY) };
    }
    const minX = Math.min(s.start.x, s.end.x);
    const minY = Math.min(s.start.y, s.end.y);
    const maxX = Math.max(s.start.x, s.end.x);
    const maxY = Math.max(s.start.y, s.end.y);
    const extra = s.shape === "arrow" ? 12 : 4;
    return {
      x: Math.max(0, minX - extra),
      y: Math.max(0, minY - extra),
      width: Math.max(1, maxX - minX + extra * 2),
      height: Math.max(1, maxY - minY + extra * 2),
    };
  };

  const drawStroke = (s) => {
    if (!canvasCtx) return;
    const kind = s.shape || "freehand";
    canvasCtx.save();
    canvasCtx.strokeStyle = strokeColor;
    canvasCtx.fillStyle = "rgba(239, 68, 68, 0.06)";
    canvasCtx.lineWidth = 2.5;
    canvasCtx.lineCap = "round";
    canvasCtx.lineJoin = "round";
    if (kind === "freehand") {
      if (!s.points?.length) { canvasCtx.restore(); return; }
      canvasCtx.beginPath();
      canvasCtx.moveTo(s.points[0].x, s.points[0].y);
      for (const p of s.points.slice(1)) canvasCtx.lineTo(p.x, p.y);
      canvasCtx.stroke();
    } else if (kind === "line") {
      canvasCtx.beginPath();
      canvasCtx.moveTo(s.start.x, s.start.y);
      canvasCtx.lineTo(s.end.x, s.end.y);
      canvasCtx.stroke();
    } else if (kind === "arrow") {
      const dx = s.end.x - s.start.x;
      const dy = s.end.y - s.start.y;
      const dist = Math.hypot(dx, dy);
      canvasCtx.beginPath();
      canvasCtx.moveTo(s.start.x, s.start.y);
      canvasCtx.lineTo(s.end.x, s.end.y);
      canvasCtx.stroke();
      if (dist >= 4) {
        const angle = Math.atan2(dy, dx);
        const head = Math.min(18, Math.max(10, dist * 0.28));
        const spread = Math.PI / 6.5;
        canvasCtx.beginPath();
        canvasCtx.moveTo(s.end.x - head * Math.cos(angle - spread), s.end.y - head * Math.sin(angle - spread));
        canvasCtx.lineTo(s.end.x, s.end.y);
        canvasCtx.lineTo(s.end.x - head * Math.cos(angle + spread), s.end.y - head * Math.sin(angle + spread));
        canvasCtx.stroke();
      }
    } else if (kind === "rect") {
      const x = Math.min(s.start.x, s.end.x);
      const y = Math.min(s.start.y, s.end.y);
      const w = Math.abs(s.end.x - s.start.x);
      const h = Math.abs(s.end.y - s.start.y);
      canvasCtx.fillRect(x, y, w, h);
      canvasCtx.strokeRect(x, y, w, h);
    } else if (kind === "ellipse") {
      const cx = (s.start.x + s.end.x) / 2;
      const cy = (s.start.y + s.end.y) / 2;
      const rx = Math.max(1, Math.abs(s.end.x - s.start.x) / 2);
      const ry = Math.max(1, Math.abs(s.end.y - s.start.y) / 2);
      canvasCtx.beginPath();
      canvasCtx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
      canvasCtx.fill();
      canvasCtx.stroke();
    }
    canvasCtx.restore();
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
    url: location.href,
    path: location.pathname + location.search + location.hash,
    selector: el ? selector(el) : "",
    tag: el ? el.localName : "",
    text: el ? (el.innerText || "").trim().slice(0, 200) : "",
    html: el ? el.outerHTML.slice(0, 800) : "",
    styles: el ? styleFor(el) : "",
    rect: rect ? { x: Math.round(rect.x), y: Math.round(rect.y), width: Math.round(rect.width), height: Math.round(rect.height) } : undefined,
  });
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
  const textInRect = (rect) => {
    const out = [];
    let total = 0;
    const rx2 = rect.x + rect.width;
    const ry2 = rect.y + rect.height;
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    let node;
    while ((node = walker.nextNode()) && total < 200) {
      const txt = (node.nodeValue || "").replace(/\s+/g, " ").trim();
      if (!txt) continue;
      const parent = node.parentElement;
      if (!parent) continue;
      const range = document.createRange();
      range.selectNodeContents(node);
      const r = range.getBoundingClientRect();
      if (!r.width || !r.height) continue;
      if (r.right < rect.x || r.left > rx2 || r.bottom < rect.y || r.top > ry2) continue;
      out.push(txt);
      total += txt.length + 1;
    }
    return out.join(" ").slice(0, 200);
  };
  const infoForRegion = (rect, kind = "region") => {
    const el = containingEl(rect);
    const rectArea = Math.max(1, rect.width * rect.height);
    const elRect = el.getBoundingClientRect();
    const tightWrapper = el !== document.body && el !== document.documentElement && elRect.width * elRect.height <= rectArea * 4;
    if (tightWrapper) return infoFor(el, kind, rect);
    const cx = Math.max(0, Math.min(innerWidth - 1, rect.x + rect.width / 2));
    const cy = Math.max(0, Math.min(innerHeight - 1, rect.y + rect.height / 2));
    const center = document.elementFromPoint(cx, cy);
    const target = center instanceof Element && center !== document.documentElement ? center : el;
    const regionText = textInRect(rect);
    return {
      type: "pick",
      kind,
      url: location.href,
      path: location.pathname + location.search + location.hash,
      selector: target && target !== document.body ? selector(target) : "",
      tag: target && target !== document.body ? target.localName : "",
      text: regionText || (target && target !== document.body ? (target.innerText || "").trim().slice(0, 200) : ""),
      html: target && target !== document.body ? target.outerHTML.slice(0, 400) : "",
      styles: target && target !== document.body ? styleFor(target) : "",
      rect: { x: Math.round(rect.x), y: Math.round(rect.y), width: Math.round(rect.width), height: Math.round(rect.height) },
    };
  };
  const distToSegment = (px, py, ax, ay, bx, by) => {
    const dx = bx - ax, dy = by - ay;
    const lenSq = dx * dx + dy * dy;
    if (lenSq === 0) return Math.hypot(px - ax, py - ay);
    const t = Math.max(0, Math.min(1, ((px - ax) * dx + (py - ay) * dy) / lenSq));
    return Math.hypot(px - (ax + t * dx), py - (ay + t * dy));
  };
  const hitStroke = (x, y) => {
    for (let i = strokes.length - 1; i >= 0; i--) {
      const s = strokes[i];
      const kind = s.shape || "freehand";
      if (kind === "freehand") {
        const pts = s.points || [];
        for (let k = 0; k < pts.length; k++) {
          if (Math.hypot(pts[k].x - x, pts[k].y - y) <= 10) return i;
          if (k > 0 && distToSegment(x, y, pts[k - 1].x, pts[k - 1].y, pts[k].x, pts[k].y) <= 10) return i;
        }
      } else if (kind === "line" || kind === "arrow") {
        if (distToSegment(x, y, s.start.x, s.start.y, s.end.x, s.end.y) <= 10) return i;
      } else if (kind === "rect") {
        const rx = Math.min(s.start.x, s.end.x), ry = Math.min(s.start.y, s.end.y);
        const rw = Math.abs(s.end.x - s.start.x), rh = Math.abs(s.end.y - s.start.y);
        if (x >= rx - 8 && x <= rx + rw + 8 && y >= ry - 8 && y <= ry + rh + 8) return i;
      } else if (kind === "ellipse") {
        const cx = (s.start.x + s.end.x) / 2, cy = (s.start.y + s.end.y) / 2;
        const rx = Math.max(6, Math.abs(s.end.x - s.start.x) / 2 + 8);
        const ry = Math.max(6, Math.abs(s.end.y - s.start.y) / 2 + 8);
        const nx = (x - cx) / rx, ny = (y - cy) / ry;
        if (nx * nx + ny * ny <= 1) return i;
      }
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
        send({ ...infoFor(r.el, "region", r.rect), text: "", html: "", styles: "", erased: true });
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
      drawing = drawShape === "freehand"
        ? { shape: "freehand", points: [{ x: e.clientX, y: e.clientY }], rect: null }
        : { shape: drawShape, start: { x: e.clientX, y: e.clientY }, end: { x: e.clientX, y: e.clientY }, rect: null };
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
      if (drawing.shape === "freehand") {
        drawing.points.push({ x: e.clientX, y: e.clientY });
      } else {
        drawing.end = constrainEnd(drawing.shape, drawing.start, { x: e.clientX, y: e.clientY }, e.shiftKey);
      }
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
      if (!stroke) { redrawStrokes(); return; }
      if (stroke.shape === "freehand") {
        if (stroke.points.length < 2) { redrawStrokes(); return; }
      } else {
        stroke.end = constrainEnd(stroke.shape, stroke.start, { x: e.clientX, y: e.clientY }, e.shiftKey);
        if (Math.hypot(stroke.end.x - stroke.start.x, stroke.end.y - stroke.start.y) < 6) {
          redrawStrokes();
          return;
        }
      }
      stroke.rect = shapeBounds(stroke);
      strokes.push(stroke);
      redrawStrokes();
      // Jangan langsung kirim ke chat; tunggu user menekan tombol Kirim setelah selesai menggambar.
      emitDrawState();
      return;
    }
    if (mode === "region") {
      const rect = { x: Math.min(start.x, e.clientX), y: Math.min(start.y, e.clientY), width: Math.abs(e.clientX - start.x), height: Math.abs(e.clientY - start.y) };
      dragBox?.remove(); dragBox = null;
      if (rect.width < 8 || rect.height < 8) return;
      const el = containingEl(rect);
      regions.push({ rect, el });
      // Tunggu repaint agar kotak seleksi biru tidak ikut tertangkap di screenshot wilayah.
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const payload = infoForRegion(rect, "region");
      const image = nativeMode ? "" : await captureRect(rect, 0, false);
      send({ ...payload, viewport: { width: innerWidth, height: innerHeight }, image });
    }
  }, true);
  window.addEventListener("click", (e) => {
    if (!on || mode !== "erase") return;
    block(e);
    const i = hitStroke(e.clientX, e.clientY);
    if (i >= 0) {
      const [s] = strokes.splice(i, 1);
      redrawStrokes();
      emitDrawState();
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
  window.addEventListener("resize", () => {
    if (canvas && (strokes.length || (on && mode === "draw"))) {
      const old = canvas;
      canvas = null;
      old?.remove();
      ensureCanvas();
      redrawStrokes();
    }
  });
  window.addEventListener("click", async (e) => {
    if (!on || mode !== "select" || !(e.target instanceof Element)) return;
    block(e);
    const el = e.target;
    stop();
    send({
      ...infoFor(el, "select"),
      image: await snap(el),
    });
  }, true);

  // --- Sistem Ref (@e1, @e2, ...) & Perintah Otomasi Agent ---
  // Ref menempel pada elemen selama halaman hidup, jadi ref lama tidak pernah pindah ke elemen lain.
  const refMap = new Map();
  const refOf = new WeakMap();
  let refCount = 0;
  const assignRef = (el) => {
    let ref = refOf.get(el);
    if (!ref) refOf.set(el, ref = `@e${++refCount}`);
    refMap.set(ref, el);
    return ref;
  };
  const resolveEl = (selOrRef) => {
    const raw = String(selOrRef || "").trim();
    if (!raw) throw new Error("Selector atau ref elemen wajib diisi.");
    if (/^@?e\d+$/i.test(raw)) {
      const key = raw.startsWith("@") ? raw.toLowerCase() : `@${raw.toLowerCase()}`;
      const el = refMap.get(key);
      if (!el || !el.isConnected) {
        throw new Error(`Ref ${key} tidak lagi valid di halaman; jalankan browser_snapshot ulang.`);
      }
      return el;
    }
    const el = document.querySelector(raw);
    if (!el) throw new Error(`Elemen tidak ditemukan: ${raw}`);
    return el;
  };

  const visible = (el) => {
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    return r.width > 0 && r.height > 0 && cs.visibility !== "hidden" && cs.display !== "none" && cs.opacity !== "0";
  };

  const clean = (text, max) => String(text || "").replace(/\s+/g, " ").trim().slice(0, max);
  const isChoice = (el) => /^(radio|checkbox|switch)$/.test(el.getAttribute("role") || (el.localName === "input" ? el.type : ""));

  const accessibleLabel = (el) => {
    const max = isChoice(el) ? 200 : 100;
    const labelledBy = el.getAttribute("aria-labelledby");
    const candidates = [
      () => labelledBy && labelledBy.split(/\s+/).map((id) => document.getElementById(id)?.innerText || "").join(" "),
      () => [...(el.labels || [])].map((l) => l.innerText).join(" "),
      () => el.getAttribute("aria-label"),
      () => el.localName !== "select" && el.innerText,
      () => el.placeholder,
      () => el.title,
      () => el.getAttribute("alt"),
      () => el.querySelector("img[alt]:not([alt=''])")?.alt || el.querySelector("svg title")?.textContent,
      // Radio/checkbox tanpa label: pakai teks baris pembungkusnya.
      () => isChoice(el) && (el.parentElement?.innerText || el.parentElement?.parentElement?.innerText),
      () => el.getAttribute("name"),
    ];
    for (const get of candidates) {
      const text = clean(get(), max);
      if (text) return text;
    }
    return "";
  };

  const roleOf = (el) => {
    const explicit = el.getAttribute("role");
    if (explicit) return explicit;
    const tag = el.localName;
    if (tag === "a") return "link";
    if (tag === "button") return "button";
    if (tag === "select") return "select";
    if (tag === "textarea") return "textarea";
    if (tag === "input") return `input:${(el.getAttribute("type") || "text").toLowerCase()}`;
    if (tag === "summary") return "button";
    if (el.isContentEditable) return "textbox";
    return "klik";
  };

  const formatRefLine = (ref, el) => {
    const role = roleOf(el);
    const label = accessibleLabel(el);
    const flags = [];
    if (el.disabled || el.getAttribute("aria-disabled") === "true") flags.push("disabled");
    if (el.checked || el.getAttribute("aria-checked") === "true") flags.push("checked");
    if (el.getAttribute("aria-expanded") === "true") flags.push("expanded");
    if (el.getAttribute("aria-selected") === "true") flags.push("selected");
    const val = (el.localName === "input" && !["checkbox", "radio", "password", "submit", "button"].includes((el.type || "").toLowerCase())) || el.localName === "textarea" || el.localName === "select"
      ? String(el.value || "").slice(0, 80)
      : "";
    const href = el.localName === "a" ? (el.getAttribute("href") || "").slice(0, 100) : "";
    let line = `${ref} [${role}]`;
    if (label) line += ` ${JSON.stringify(label)}`;
    if (val) line += ` value=${JSON.stringify(val)}`;
    if (href) line += ` -> ${href}`;
    if (el.localName === "select") {
      const names = [...el.options].slice(0, 15).map((o) => clean(o.text, 40));
      line += ` options=${JSON.stringify(names)}${el.options.length > 15 ? "…" : ""}`;
    }
    if (flags.length) line += ` (${flags.join(", ")})`;
    return line;
  };

  const errorSummary = () => ({
    consoleErrors: consoleLogs.filter((l) => l.level === "error").length,
    consoleWarnings: consoleLogs.filter((l) => l.level === "warn").length,
    networkFailed: networkLogs.filter((n) => !n.ok).length,
  });

  const INTERACTIVE_QUERY = [
    "a[href]",
    "button",
    "input:not([type=hidden])",
    "textarea",
    "select",
    "summary",
    "[role=button]",
    "[role=link]",
    "[role=tab]",
    "[role=menuitem]",
    "[role=checkbox]",
    "[role=radio]",
    "[role=switch]",
    "[role=combobox]",
    "[role=option]",
    "[role=textbox]",
    "[contenteditable=true]",
  ].join(", ");

  const OVERLAY_QUERY = "[role=listbox],[role=menu],[role=alert],[role=status]";
  const isModal = (el) => {
    if (el.getAttribute("aria-modal") === "true") return true;
    try { return el.matches(":modal"); } catch { return false; }
  };
  const activeDialog = () =>
    [...document.querySelectorAll("dialog[open],[role=dialog],[role=alertdialog]")].filter((el) => isModal(el) && visible(el)).pop();

  /**
   * Outline halaman sesuai urutan baca: teks dan kontrol (dengan ref) dalam satu daftar,
   * sehingga konteks tiap tombol/input terlihat dari baris di sekitarnya.
   */
  const outline = (roots, { maxText, interactiveOnly, viewportOnly }) => {
    const lines = [];
    let buf = "";
    let size = 0;
    let refs = 0;
    let truncated = false;
    const add = (line) => {
      if (truncated) return;
      if (size + line.length > maxText) { truncated = true; return; }
      lines.push(line);
      size += line.length + 1;
    };
    const flush = (prefix = "") => {
      const text = clean(buf.replace(/(\s*\|\s*)+$/, ""), 600);
      buf = "";
      if (text && !interactiveOnly) add(prefix + text);
    };
    const onScreen = (r) => r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;
    const walk = (node, quiet, pointer) => {
      if (truncated) return;
      if (node.nodeType === Node.TEXT_NODE) {
        if (!quiet && node.data.trim()) {
          if (viewportOnly) {
            const range = document.createRange();
            range.selectNodeContents(node);
            if (!onScreen(range.getBoundingClientRect())) return;
          }
          buf += node.data;
        } else if (!quiet) buf += " ";
        return;
      }
      if (!(node instanceof Element) || /^(script|style|noscript|template|head|option)$/.test(node.localName)) return;
      const el = node;
      const tag = el.localName;
      const cs = getComputedStyle(el);
      if (cs.display === "none") return;
      const choice = isChoice(el);
      // Radio/checkbox kustom sering menyembunyikan input asli dengan opacity 0.
      if (cs.opacity === "0" && !choice) return;
      const known = el.matches(INTERACTIVE_QUERY);
      if (!known && (el.hasAttribute("inert") || el.getAttribute("aria-hidden") === "true")) return;
      const shown = cs.visibility === "visible";
      const rect = el.getBoundingClientRect();
      const control = tag === "label" ? el.control : null;
      const choiceLabel = control && isChoice(control);
      const hiddenChoice = choiceLabel && getComputedStyle(control).display === "none";
      const clickable = cs.cursor === "pointer" && !pointer && !control && tag !== "body" && tag !== "html";
      const interactive = (known || hiddenChoice || clickable) && shown && rect.width > 0 && rect.height > 0;
      if (interactive && (!viewportOnly || onScreen(rect))) {
        flush();
        if (refs >= 200) { truncated = true; return; }
        refs++;
        const line = formatRefLine(assignRef(el), el);
        add(hiddenChoice ? line.replace("[klik]", `[input:${control.type}]`) + (control.checked ? " (checked)" : "") : line);
      }
      if (tag === "img" && !quiet && !interactive && el.alt && (!viewportOnly || onScreen(rect))) buf += ` [gambar: ${clean(el.alt, 80)}] `;
      if (/^(input|textarea|select|svg|canvas)$/.test(tag)) return;
      const block = !/^(inline|contents|table-cell)/.test(cs.display);
      if (block) flush();
      const mute = quiet || interactive || !!choiceLabel || !shown;
      const kids = el.shadowRoot ? el.shadowRoot.childNodes
        : tag === "slot" && el.assignedNodes().length ? el.assignedNodes() : el.childNodes;
      for (const kid of kids) {
        // visibility bisa dibuka lagi oleh anak elemen, tetapi teks langsung ikut induknya.
        walk(kid, kid.nodeType === Node.TEXT_NODE ? mute : quiet || interactive || !!choiceLabel, pointer || cs.cursor === "pointer");
      }
      if (cs.display === "table-cell" && buf.trim()) buf += " | ";
      const level = /^h([1-6])$/.exec(tag)?.[1];
      if (block) flush(level ? "#".repeat(Number(level)) + " " : "");
    };
    for (const root of roots) {
      walk(root, false, false);
      flush();
    }
    return { lines, truncated };
  };

  /** Tunggu DOM, request baru, dan navigasi tenang; false bila masih sibuk saat batas habis. */
  const settle = (maxMs = 4000) => new Promise((resolve) => {
    const start = Date.now();
    let last = start;
    const observer = new MutationObserver(() => { last = Date.now(); });
    observer.observe(document, {
      subtree: true, childList: true, characterData: true,
      attributes: true, attributeFilter: ["class", "hidden", "open", "disabled", "aria-expanded", "data-state"],
    });
    const timer = setInterval(() => {
      const now = Date.now();
      // Abaikan long-poll dan unduhan: hanya request/navigasi yang baru dimulai yang ditunggu.
      const busy = document.readyState === "loading" || now - leavingAt < 4000 ||
        [...inflight].some((r) => now - r.started < 3000);
      const quiet = !busy && now - last >= 150;
      if (!quiet && now - start < maxMs) return;
      clearInterval(timer);
      observer.disconnect();
      resolve(quiet);
    }, 50);
  });

  // Gambar untuk agent: cukup terbaca, tetapi ringan bagi model kecil.
  const agentImage = (source) => {
    const scale = Math.min(1, 1280 / source.width, 4000 / source.height);
    if (scale === 1) return source.toDataURL("image/png");
    const out = document.createElement("canvas");
    out.width = Math.max(1, Math.round(source.width * scale));
    out.height = Math.max(1, Math.round(source.height * scale));
    const ctx = out.getContext("2d");
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(source, 0, 0, out.width, out.height);
    return out.toDataURL("image/png");
  };

  // Keep edited pages alive until the next document load. Never copy form values to the host.
  let edited = false;
  if (nativeMode) {
    const markEdited = () => { edited = true; };
    window.addEventListener("input", markEdited, { capture: true, once: true });
    window.addEventListener("change", markEdited, { capture: true, once: true });
  }

  const commands = {
    idleUrl() {
      if (document.readyState !== "complete" || edited || window.onbeforeunload ||
          document.activeElement?.tagName === "IFRAME" || on || drawing || strokes.length) return null;
      for (const media of document.querySelectorAll("audio,video")) {
        if (!media.paused && !media.ended) return null;
      }
      // The last SPA route may have changed while polling was stopped in the background.
      return location.href;
    },
    status() {
      return {
        url: location.href,
        title: document.title,
        viewport: { width: innerWidth, height: innerHeight },
        errors: errorSummary(),
      };
    },
    async snapshot({ selector: sel, interactiveOnly = false, maxText, wait = true } = {}) {
      const settled = wait ? await settle() : true;
      for (const [ref, el] of refMap) if (!el.isConnected) refMap.delete(ref);
      const limit = Math.min(Math.max(Number(maxText) || 8000, 500), 20000);
      const dialog = sel ? null : activeDialog();
      const roots = sel ? [resolveEl(sel)] : dialog
        ? [dialog, ...[...document.querySelectorAll(OVERLAY_QUERY)].filter((el) => !dialog.contains(el) && visible(el))]
        : [document.body].filter(Boolean);
      const options = { maxText: limit, interactiveOnly: Boolean(interactiveOnly) };
      let result = outline(roots, options);
      const cut = result.truncated;
      // Halaman panjang: utamakan yang sedang terlihat, bukan sekadar bagian awal DOM.
      if (cut && !sel) result = outline(roots, { ...options, viewportOnly: true });
      const errors = errorSummary();
      const maxY = Math.max(0, (document.documentElement?.scrollHeight || 0) - innerHeight);
      const notes = [`Judul: ${document.title}`];
      if (maxY) notes.push(`Gulir: ${Math.round(scrollY)}/${maxY}px`);
      if (errors.consoleErrors || errors.networkFailed) notes.push(`Error: console ${errors.consoleErrors}, network ${errors.networkFailed}`);
      if (dialog) notes.push("Dialog terbuka: hanya isi dialog yang ditampilkan.");
      if (!settled) notes.push("Halaman masih memuat; panggil browser_wait bila isi belum lengkap.");
      if (cut) notes.push(sel ? "Isi dipotong; naikkan maxText." : "Halaman panjang: hanya bagian yang terlihat. Gulir lalu snapshot lagi, atau isi selector.");
      return {
        url: location.href,
        title: document.title,
        errors,
        text: [...notes, "", ...(result.lines.length ? result.lines : ["(tidak ada isi yang terlihat)"])].join("\n"),
      };
    },
    async elementRect({ selector: sel } = {}) {
      const el = resolveEl(sel);
      el.scrollIntoView({ behavior: "instant", block: "center", inline: "center" });
      await new Promise((r) => setTimeout(r, 60));
      const r = el.getBoundingClientRect();
      const fits = r.width > 0 && r.height > 0 && r.left >= 0 && r.top >= 0 && r.right <= innerWidth + 1 && r.bottom <= innerHeight + 1;
      return { fits, rect: { x: r.left, y: r.top, width: r.width, height: r.height }, width: innerWidth, height: innerHeight };
    },
    html({ selector: sel } = {}) {
      const el = sel ? resolveEl(sel) : document.body;
      return (el?.outerHTML || "").slice(0, 20000);
    },
    click({ selector: sel } = {}) {
      const el = resolveEl(sel);
      if (el.matches(":disabled") || el.getAttribute("aria-disabled") === "true") {
        throw new Error(`${sel} (${accessibleLabel(el) || name(el)}) sedang nonaktif; lengkapi isian yang diwajibkan lebih dulu.`);
      }
      el.scrollIntoView({ behavior: "instant", block: "center" });
      const r = el.getBoundingClientRect();
      const opts = { bubbles: true, cancelable: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 };
      el.dispatchEvent(new PointerEvent("pointerdown", opts));
      el.dispatchEvent(new MouseEvent("mousedown", opts));
      el.dispatchEvent(new PointerEvent("pointerup", opts));
      el.dispatchEvent(new MouseEvent("mouseup", opts));
      el.click();
      return `Diklik: ${sel} (${accessibleLabel(el) || name(el)})`;
    },
    hover({ selector: sel } = {}) {
      const el = resolveEl(sel);
      el.scrollIntoView({ behavior: "instant", block: "center" });
      const r = el.getBoundingClientRect();
      const opts = { bubbles: true, cancelable: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2 };
      el.dispatchEvent(new PointerEvent("pointerover", opts));
      el.dispatchEvent(new PointerEvent("pointerenter", { ...opts, bubbles: false }));
      el.dispatchEvent(new MouseEvent("mouseover", opts));
      el.dispatchEvent(new MouseEvent("mouseenter", { ...opts, bubbles: false }));
      el.dispatchEvent(new MouseEvent("mousemove", opts));
      return `Hover: ${sel} (${accessibleLabel(el) || name(el)})`;
    },
    type({ selector: sel, text = "", submit = false, clear = true } = {}) {
      const el = resolveEl(sel);
      el.scrollIntoView({ behavior: "instant", block: "center" });
      el.focus();
      const nextText = String(text);
      const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
      if (el.isContentEditable) {
        el.textContent = clear ? nextText : (el.textContent || "") + nextText;
      } else if (setter) {
        setter.call(el, clear ? nextText : (el.value || "") + nextText);
      } else {
        el.value = clear ? nextText : (el.value || "") + nextText;
      }
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      if (submit) {
        el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", bubbles: true, cancelable: true }));
        el.dispatchEvent(new KeyboardEvent("keyup", { key: "Enter", code: "Enter", bubbles: true }));
        el.form?.requestSubmit();
      }
      return `Diisi: ${sel}`;
    },
    select({ selector: sel, value = "" } = {}) {
      const el = resolveEl(sel);
      const target = String(value);
      if (el.localName === "select") {
        const opts = [...el.options];
        const match =
          opts.find((o) => o.value === target) ||
          opts.find((o) => o.text.trim() === target) ||
          opts.find((o) => o.text.trim().toLowerCase() === target.toLowerCase());
        if (!match) throw new Error(`Opsi tidak ditemukan di ${sel}: ${target}`);
        el.value = match.value;
        el.dispatchEvent(new Event("input", { bubbles: true }));
        el.dispatchEvent(new Event("change", { bubbles: true }));
        return `Dipilih: ${match.text.trim()} (${match.value})`;
      }
      throw new Error(`Elemen ${sel} bukan <select>. Gunakan browser_click untuk combobox kustom.`);
    },
    press({ key, selector: sel } = {}) {
      const k = String(key || "");
      if (!k) throw new Error("Parameter key wajib diisi.");
      const el = sel ? resolveEl(sel) : (document.activeElement || document.body);
      if (sel && typeof el.focus === "function") el.focus();
      const code = k.length === 1 ? `Key${k.toUpperCase()}` : k;
      const down = new KeyboardEvent("keydown", { key: k, code, bubbles: true, cancelable: true });
      const notPrevented = el.dispatchEvent(down);
      if (k === "Enter" && notPrevented && el.form) {
        el.form.requestSubmit();
      }
      el.dispatchEvent(new KeyboardEvent("keyup", { key: k, code, bubbles: true }));
      return `Tombol ditekan: ${k}`;
    },
    scroll({ direction = "down", amount = 500, selector: sel } = {}) {
      if (sel) {
        const el = resolveEl(sel);
        el.scrollIntoView({ behavior: "instant", block: "center" });
      } else {
        const px = Number(amount) || 500;
        switch (direction) {
          case "up": window.scrollBy(0, -px); break;
          case "down": window.scrollBy(0, px); break;
          case "left": window.scrollBy(-px, 0); break;
          case "right": window.scrollBy(px, 0); break;
          case "top": window.scrollTo(0, 0); break;
          case "bottom": window.scrollTo(0, document.documentElement?.scrollHeight || 0); break;
          default: window.scrollBy(0, px); break;
        }
      }
      return {
        x: Math.round(scrollX),
        y: Math.round(scrollY),
        maxY: Math.max(0, (document.documentElement?.scrollHeight || 0) - innerHeight),
      };
    },
    async wait({ selector: sel, text, timeoutMs = 10000 } = {}) {
      if (!sel && !text) throw new Error("Isi selector atau text untuk browser_wait.");
      const deadline = Date.now() + Math.min(Math.max(Number(timeoutMs) || 10000, 100), 30000);
      while (Date.now() < deadline) {
        let matched = true;
        if (sel) {
          try {
            const el = resolveEl(sel);
            if (!visible(el)) matched = false;
          } catch {
            matched = false;
          }
        }
        if (matched && text) {
          if (!(document.body?.innerText || "").includes(String(text))) matched = false;
        }
        if (matched) return { matched: true, url: location.href, title: document.title };
        await new Promise((r) => setTimeout(r, 100));
      }
      throw new Error(`Waktu habis menunggu ${sel ? `elemen "${sel}"` : `teks "${text}"`}.`);
    },
    console({ level = "all", limit = 50, clear = false } = {}) {
      const lv = String(level || "all").toLowerCase();
      const filtered = lv === "all" ? consoleLogs : consoleLogs.filter((x) => x.level === lv);
      const max = Math.min(Math.max(Number(limit) || 50, 1), MAX_BUFFER);
      const items = filtered.slice(-max);
      if (clear) consoleLogs.length = 0;
      return { total: filtered.length, items };
    },
    network({ failedOnly = false, limit = 50, clear = false } = {}) {
      const filtered = failedOnly ? networkLogs.filter((x) => !x.ok) : networkLogs;
      const max = Math.min(Math.max(Number(limit) || 50, 1), MAX_BUFFER);
      const items = filtered.slice(-max);
      if (clear) networkLogs.length = 0;
      return { total: filtered.length, items };
    },
    async screenshot({ selector: sel, fullPage = false } = {}) {
      const shot = shotLib();
      if (!shot?.domToCanvas) throw new Error("Renderer screenshot DOM tidak tersedia.");
      const target = sel ? resolveEl(sel) : document.body;
      const ctx = await shot.createContext(target, { timeout: 6000, backgroundColor: backdrop(target) });
      const fullCanvas = await shot.domToCanvas(ctx);
      if (sel || fullPage) {
        return {
          dataUrl: agentImage(fullCanvas),
          caption: sel ? `Screenshot elemen ${sel} (${location.href})` : `Screenshot halaman penuh (${location.href})`,
        };
      }
      // Crop ke viewport saat ini
      const dpr = Math.min(2, devicePixelRatio || 1);
      const out = document.createElement("canvas");
      out.width = Math.max(1, Math.round(innerWidth * dpr));
      out.height = Math.max(1, Math.round(innerHeight * dpr));
      const octx = out.getContext("2d");
      const br = document.body.getBoundingClientRect();
      const sx = fullCanvas.width / (br.width || fullCanvas.width);
      const sy = fullCanvas.height / (br.height || fullCanvas.height);
      octx.fillStyle = backdrop(document.body);
      octx.fillRect(0, 0, out.width, out.height);
      octx.drawImage(fullCanvas, -br.left * sx, -br.top * sy, innerWidth * sx, innerHeight * sy, 0, 0, out.width, out.height);
      return {
        dataUrl: agentImage(out),
        caption: `Screenshot viewport (${location.href})`,
      };
    },
    history({ delta = 0 } = {}) {
      history.go(Number(delta) || 0);
      return "ok";
    },
    drawShape({ shape } = {}) {
      if (typeof shape === "string" && DRAW_SHAPES.includes(shape)) drawShape = shape;
      emitDrawState();
      return { shape: drawShape, count: strokes.length };
    },
    drawUndo() {
      if (strokes.length) {
        strokes.pop();
        redrawStrokes();
        emitDrawState();
      }
      return { count: strokes.length };
    },
    drawClear() {
      strokes.length = 0;
      drawing = null;
      redrawStrokes();
      emitDrawState();
      return { count: 0 };
    },
    async drawCommit({ includeImage = true, pad = 20 } = {}) {
      if (!strokes.length) throw new Error("Belum ada coretan untuk dikirim.");
      let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
      for (const s of strokes) {
        const b = s.rect || shapeBounds(s);
        if (b.x < minX) minX = b.x;
        if (b.y < minY) minY = b.y;
        if (b.x + b.width > maxX) maxX = b.x + b.width;
        if (b.y + b.height > maxY) maxY = b.y + b.height;
      }
      const x = Math.max(0, Math.floor(minX - pad));
      const y = Math.max(0, Math.floor(minY - pad));
      const width = Math.max(1, Math.min(innerWidth - x, Math.ceil(maxX - minX + pad * 2)));
      const height = Math.max(1, Math.min(innerHeight - y, Math.ceil(maxY - minY + pad * 2)));
      const unionRect = { x, y, width, height };
      const payload = infoForRegion(unionRect, "draw");
      const image = includeImage ? await captureRect(unionRect, 0, true) : "";
      const shapes = [...new Set(strokes.map((s) => s.shape || "freehand"))];
      return {
        ...payload,
        rect: unionRect,
        viewport: { width: innerWidth, height: innerHeight },
        shapes,
        count: strokes.length,
        image,
      };
    },
    async captureRect({ rect, pad = 0, includeCanvas = false } = {}) {
      if (!rect || typeof rect.width !== "number" || typeof rect.height !== "number") return { image: "" };
      return { image: await captureRect(rect, pad, includeCanvas) };
    },
    async eval({ expression } = {}) {
      const value = await (0, eval)(String(expression || ""));
      try {
        return JSON.parse(JSON.stringify(value ?? null));
      } catch {
        return String(value);
      }
    },
  };

  // --- Expose bridge API ---
  if (nativeMode) {
    const pendingCmds = new Map();
    const api = {
      setPick: setPickMode,
      drainEvents() {
        const events = queuedEvents.splice(0, queuedEvents.length);
        return {
          url: location.href,
          title: document.title,
          errors: errorSummary(),
          events,
        };
      },
      startCmd(id, cmdName, args) {
        const fn = commands[cmdName];
        if (!fn) return { done: true, ok: false, result: `Perintah tidak dikenal: ${cmdName}` };
        try {
          const out = fn(args || {});
          if (out && typeof out.then === "function") {
            pendingCmds.set(id, { done: false });
            out.then(
              (val) => pendingCmds.set(id, { done: true, ok: true, result: val }),
              (err) => pendingCmds.set(id, { done: true, ok: false, result: String(err?.message || err) }),
            );
            return { done: false };
          }
          return { done: true, ok: true, result: out };
        } catch (err) {
          return { done: true, ok: false, result: String(err?.message || err) };
        }
      },
      pollCmd(id) {
        const entry = pendingCmds.get(id);
        if (!entry) return { done: true, ok: false, result: "Perintah tidak ditemukan." };
        if (entry.done) pendingCmds.delete(id);
        return entry;
      },
    };
    Object.defineProperty(window, bridgeKey, {
      value: api,
      configurable: false,
      enumerable: false,
      writable: false,
    });
  } else {
    window.addEventListener("message", async (e) => {
      if (e.source !== window.parent || e.data?.vanta !== "cmd") return;
      const { id, name: cmdName, args } = e.data;
      try {
        const fn = commands[cmdName];
        if (!fn) throw new Error(`Perintah tidak dikenal: ${cmdName}`);
        send({ type: "result", id, ok: true, result: await fn(args || {}) });
      } catch (err) {
        send({ type: "result", id, ok: false, result: String(err?.message || err) });
      }
    });

    // Laporkan halaman aktif di mode iframe (termasuk perpindahan rute SPA).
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
  }
})();
