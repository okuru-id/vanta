#!/usr/bin/env python3
"""Measure the Studio canvas in WebKitGTK with the same settings as the desktop app.

Usage: python3 scripts/bench-studio.py [--only SCENARIO] [layers ...]     (default: 100 1000)
Opens a window for about 20 seconds per run. Keep it visible, or frames are throttled.
Needs python3-gi, gir1.2-webkit2-4.1 and node_modules in ui/.
"""
import functools, glob, http.server, json, os, re, subprocess, sys, tempfile, threading, time
from urllib.parse import quote

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CONFIG = """
import base from "./vite.config.ts";
export default { ...base, base: "./", build: { ...base.build, outDir: process.env.BENCH_OUT, rollupOptions: { input: "bench/index.html" } } };
"""


def run(layers, only, url):
    # Read before WebKit starts, so the numbers follow src-tauri/src/desktop.rs.
    source = open(f"{ROOT}/src-tauri/src/desktop.rs").read()
    for key, value in re.findall(r'^\s+\("([A-Za-z_]+)", "([\d.]+)"\),$', source, re.M):
        os.environ.setdefault(key, value)
    connected = [p for p in glob.glob("/sys/class/drm/*/status") if open(p).read().strip() == "connected"]
    vendors = [open(os.path.dirname(p) + "/device/device/vendor").read().strip() for p in connected]
    mesa = "/usr/share/glvnd/egl_vendor.d/50_mesa.json"
    if vendors and "0x10de" not in vendors and os.path.exists(mesa):
        os.environ.setdefault("__EGL_VENDOR_LIBRARY_FILENAMES", mesa)
    import gi
    gi.require_version("Gdk", "3.0")
    gi.require_version("Gtk", "3.0")
    gi.require_version("WebKit2", "4.1")
    from gi.repository import Gdk, GLib, Gtk, WebKit2
    Gtk.init([])
    display = Gdk.Display.get_default()
    rate = max(display.get_monitor(i).get_refresh_rate() for i in range(display.get_n_monitors())) / 1000
    if type(display).__name__ == "GdkWaylandDisplay" and rate >= 90:
        os.environ.setdefault("WEBKIT_DMABUF_RENDERER_FORCE_SHM", "1")

    limits = WebKit2.MemoryPressureSettings.new()
    limits.set_memory_limit(128)
    limits.set_strict_threshold(0.80)
    limits.set_conservative_threshold(0.60)
    limits.set_kill_threshold(0.0)
    context = WebKit2.WebContext(memory_pressure_settings=limits)
    context.set_cache_model(WebKit2.CacheModel.DOCUMENT_VIEWER)
    content = WebKit2.UserContentManager()
    view = WebKit2.WebView(web_context=context, user_content_manager=content)
    features = WebKit2.Settings.get_all_features()
    for feature in (features.get(i) for i in range(features.get_length())):
        if feature.get_identifier() == "PreferPageRenderingUpdatesNear60FPS":
            view.get_settings().set_feature_enabled(feature, False)
    window = Gtk.Window(title=f"Studio bench: {layers} layers", default_width=1600, default_height=950)
    window.add(view)

    def processes():
        found, queue = [], [os.getpid()]
        while queue:
            pid = queue.pop()
            for task in glob.glob(f"/proc/{pid}/task/*/children"):
                for child in open(task).read().split():
                    queue.append(int(child))
                    if open(f"/proc/{child}/comm").read().startswith("WebKitWebProces"):
                        found.append(int(child))
        return found

    def sample():
        """RAM and GPU memory in MiB, CPU and GPU time in ms, all for the web process."""
        ram = gpu = cpu = busy = 0
        for pid in processes():
            ram += int(re.search(r"^Pss:\s+(\d+)", open(f"/proc/{pid}/smaps_rollup").read(), re.M)[1]) / 1024
            stat = open(f"/proc/{pid}/stat").read().rsplit(")", 1)[1].split()
            cpu += (int(stat[11]) + int(stat[12])) * 1000 / os.sysconf("SC_CLK_TCK")
            clients = {}
            for path in glob.glob(f"/proc/{pid}/fdinfo/*"):
                try:
                    text = open(path).read()
                except OSError:
                    continue
                client = re.search(r"drm-client-id:\s+(\d+)", text)
                if client:
                    clients[client[1]] = text
            for text in clients.values():
                units = {"KiB": 1 / 1024, "MiB": 1, "": 1 / 1048576}
                gpu += sum(int(n) * units[u] for n, u in re.findall(r"drm-total-\S+:\s+(\d+) ?(\w*)", text))
                busy += sum(int(n) for n in re.findall(r"drm-engine-render:\s+(\d+) ns", text)) / 1e6
        return {"ram": ram, "gpu": gpu, "cpu": cpu, "busy": busy, "at": time.monotonic()}

    state = {"code": 1}

    def report(row, before):
        after = sample()
        span = (after["at"] - before["at"]) * 10 if before else 0
        load = [f"{(after[k] - before[k]) / span:5.0f}%" if span else "     -" for k in ("cpu", "busy")]
        times = [f"{row[k]:7.1f}" if k in row else "      -" for k in ("p50", "p95", "max", "script", "style", "settle")]
        print(f"{layers:6} {row['name']:12} {' '.join(times)} {row.get('nodes', '-'):>6} {after['ram']:6.0f} {after['gpu']:6.0f} {' '.join(load)}", flush=True)
        return after

    def rest():
        before = sample()
        def visible():
            hidden = report({"name": "idle"}, before)
            window.hide()
            GLib.timeout_add(3000, lambda: (report({"name": "hidden"}, hidden), state.update(code=0), Gtk.main_quit()) and False)
            return False
        GLib.timeout_add(2000, visible)

    def message(_, result):
        row = json.loads(result.get_js_value().to_string())
        if "error" in row:
            print("Page error:", row["error"], file=sys.stderr)
            Gtk.main_quit()
        elif "begin" in row:
            state["before"] = sample()
        elif "done" in row:
            rest()
        elif row["name"] == "open":
            print(f"{layers:6} {'open':12} {row['ms']:7.0f} ms", flush=True)
        else:
            report(row, state["before"])

    content.register_script_message_handler("bench")
    content.connect("script-message-received::bench", message)
    view.connect("web-process-terminated", lambda *_: (print("Web process crashed", file=sys.stderr), Gtk.main_quit()))
    window.connect("destroy", Gtk.main_quit)
    GLib.timeout_add_seconds(60, lambda: (print("Timed out", file=sys.stderr), Gtk.main_quit()) and False)
    window.show_all()
    view.load_uri(f"{url}?layers={layers}&only={quote(only)}")
    Gtk.main()
    return state["code"]


def main():
    args = sys.argv[1:]
    if args[:1] == ["--run"]:
        sys.exit(run(int(args[1]), args[2], args[3]))
    only = args[1] if args[:1] == ["--only"] else ""
    sizes = args[2:] if only else args
    with tempfile.TemporaryDirectory() as out:
        config = f"{ROOT}/ui/.bench.config.ts"
        try:
            with open(config, "w") as file:
                file.write(CONFIG)
            subprocess.run(["npx", "vite", "build", "--config", config, "--logLevel", "error"],
                           cwd=f"{ROOT}/ui", env={**os.environ, "BENCH_OUT": out}, check=True, timeout=300)
        finally:
            os.path.exists(config) and os.remove(config)
        class Handler(http.server.SimpleHTTPRequestHandler):
            def log_message(self, *_): pass
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Handler, directory=out))
        threading.Thread(target=server.serve_forever, daemon=True).start()
        print("Times in ms, memory in MiB. CPU and GPU are shares of one core and of the render engine.")
        print("layers scenario         p50     p95     max  script   style  settle  nodes    RAM    GPU    CPU    GPU")
        failed = 0
        for layers in sizes or ["100", "1000"]:
            # WebKit reads its environment once, so every run gets a fresh process.
            failed |= subprocess.run([sys.executable, __file__, "--run", layers, only, f"http://127.0.0.1:{server.server_port}/bench/index.html"], timeout=70).returncode
        server.shutdown()
    sys.exit(failed)


if __name__ == "__main__":
    main()
