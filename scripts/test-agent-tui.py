"""Linux TUI smoke test. Requires tmux and a Vanta release build."""
import base64
import json
import os
from pathlib import Path
import shlex
import sqlite3
import subprocess
import tempfile
import time


def smoke(root):
    exe = Path(__file__).resolve().parents[1] / "src-tauri/target/release/vanta"
    env = dict(os.environ, XDG_CONFIG_HOME=str(root), DISPLAY="", WAYLAND_DISPLAY="",
               SHELL="/bin/bash", TMUX="")
    project = root / "project"
    project.mkdir()
    skill = root / ".agents/skills/demo"
    skill.mkdir(parents=True)
    (skill / "SKILL.md").write_text("---\nname: demo\ndescription: Demo skill\n---\n")
    for name in ["model", "inspect"]:
        folder = skill.parent / name
        folder.mkdir()
        (folder / "SKILL.md").write_text(f"---\nname: {name}\ndescription: Conflict {name}\n---\n")
    clipboard = root / "wl-copy"
    clipboard.write_text('#!/bin/sh\ncat > "$HOME/copied"\n')
    clipboard.chmod(0o755)
    env.update(HOME=str(root), PATH=str(root) + ":" + env["PATH"], WAYLAND_DISPLAY="test")
    (project / "test image.png").write_bytes((exe.parents[2] / "icons/32x32.png").read_bytes())
    (project / "agent.py").write_bytes(Path(__file__).with_name("test-agent-cli.py").read_bytes())

    def cli(*args, cwd=project):
        return subprocess.check_output([exe, "agent", *args], env=env, cwd=cwd, text=True, timeout=10)

    cli("list")
    profiles = [dict(id=str(i), name=name, cwd=str(root), command="python3 agent.py mock")
                for i, name in enumerate(["Codex (test)", "Codex (work)", "Pi"])]
    profiles[1]["command"] = "python3 codex.py mock"
    (project / "codex.py").write_bytes((project / "agent.py").read_bytes())
    env["CODEX_HOME"] = str(root / "codex")
    sessions = root / "codex/sessions"
    sessions.mkdir(parents=True)
    log = sessions / "session.jsonl"
    def set_quota(used):
        limits = dict(limit_id="codex", primary=dict(window_minutes=300, used_percent=used))
        log.write_text(json.dumps(dict(payload=dict(type="token_count", rate_limits=limits))))
    set_quota(26)
    db = sqlite3.connect(root / "vanta/vanta.db")
    with db:
        db.execute("INSERT INTO kv VALUES (?,?)", ("vanta-agent-profiles", json.dumps(profiles)))
    socket = str(root / "tmux.sock")

    def tmux(*args):
        return subprocess.check_output(["tmux", "-S", socket, *args], text=True, env=env, timeout=10)

    def wait_for(text, *, absent=None):
        deadline = time.monotonic() + 10
        while True:
            screen = tmux("capture-pane", "-p")
            if text in screen and (absent is None or absent not in screen):
                return screen
            assert time.monotonic() < deadline, (text, absent, screen)
            time.sleep(0.08)

    def check_footer(screen, profile, model, directory):
        lines = screen.splitlines()
        assert "╰" in lines[-3], screen
        assert f"{profile} · {model}" in lines[-2], screen
        assert lines[-2].rstrip().endswith(str(directory)), screen
        assert profile not in lines[0] and model not in lines[0], screen

    def send(*keys):
        tmux("send-keys", "--", *keys)

    def mouse_capture():
        flags = tmux("display-message", "-p",
                     "#{mouse_any_flag} #{mouse_button_flag} #{mouse_standard_flag}").split()
        assert len(flags) == 3, flags
        return "1" in flags

    def wheel(up):
        # Inject terminal SGR mouse reports over the conversation pane.
        report = f"\x1b[<{64 if up else 65};12;8M"
        tmux("send-keys", "-H", *(f"{byte:02x}" for byte in report.encode()))

    def start(*args):
        send(shlex.join([str(exe), "agent", *args]), "Enter")

    tmux("new-session", "-d", "-x", "98", "-y", "26", "-c", str(project), "bash --norc")
    try:
        start()
        wait_for("Pilih Agent")
        send("Down", "Enter")
        screen = wait_for("Siap")
        check_footer(screen, "Codex (work)", "mini", project)
        assert "Sisa 5h 74%" in wait_for("Sisa 5h 74%").splitlines()[-2]
        set_quota(34)
        send("/quota", "Enter")
        wait_for("Sisa kuota 5h 66%")
        send("Escape")
        set_quota(37)
        send("halo", "Enter")
        wait_for("1 halo")
        wait_for("Sisa 5h 63%")
        send("permission", "Enter")
        wait_for("Izin diperlukan")
        send("Enter")
        wait_for("2 yes")
        send("C-q")
        wait_for("bash-")
        thread_id, = [row.split()[0] for row in cli("threads").splitlines()]
        assert not cli("threads", cwd=root)
        start()
        screen = wait_for("Siap")
        assert "Codex (work)" in screen and "Thread baru" in screen and "halo" not in screen
        send("C-r")
        wait_for("Lanjutkan thread")
        send("Enter")
        wait_for("2 yes")
        wait_for("Siap")
        send("lanjut", "Enter")
        print(wait_for("Earlier conversation"))
        send("C-q")
        wait_for("bash-")
        history = [json.loads(row[0])["text"] for row in db.execute(
            "SELECT value FROM kv WHERE key LIKE ? ORDER BY key", (f"agent-history/{thread_id}/%",))]
        assert history[:5] == ["halo", "1 halo", "permission", "2 yes", "lanjut"], history
        assert "user: halo" in history[-1] and "agent: 2 yes" in history[-1]
        start("resume", thread_id)
        wait_for("Siap")
        tmux("resize-window", "-x", "48", "-y", "16")
        screen = wait_for("Ctrl+T Aktivitas", absent="Ctrl+R Resume")
        check_footer(screen, "Codex (work)", "mini", "/project")
        print(screen)
        send("/new", "Enter")
        wait_for("Thread baru")
        send("C-q")
        wait_for("bash-")
        start("codex")
        wait_for("Pilih Agent")
        send("Enter")
        wait_for("Siap")
        send("C-q")
        wait_for("bash-")
        start("chat", "pi")
        wait_for("Siap")
        send("tes", "Enter")
        wait_for("1 tes")
        send("C-q")
        wait_for("bash-")
        assert len(cli("threads").splitlines()) == 2

        # Desktop legacy base plus incremental history and an archived sibling.
        with db:
            index = "vanta-agent-threads"
            rows = json.loads(db.execute("SELECT value FROM kv WHERE key=?", (index,)).fetchone()[0])
            row = dict(id="desktop", title="Desktop", cwd=str(project), profile=profiles[0])
            rows.extend([row, dict(row, id="archived", archivedAt=100)])
            db.execute("UPDATE kv SET value=? WHERE key=?", (json.dumps(rows), index))
            db.execute("INSERT INTO kv VALUES (?,?)", ("vanta-agent-history-desktop",
                       json.dumps([dict(role="user", text="pesan lama")])))
            db.execute("INSERT INTO kv VALUES (?,?)", ("agent-history/desktop/00000000000000000001",
                       json.dumps(dict(role="agent", text="jawaban lama"))))
        assert "archived" not in cli("threads")
        start("resume", "desktop")
        wait_for("jawaban lama")
        wait_for("Siap")
        send("berikut", "Enter")
        wait_for("Earlier conversation")
        send("C-q")
        wait_for("bash-")
        saved = db.execute("SELECT value FROM kv WHERE key=?",
                           ("agent-history/desktop/00000000000000000003",)).fetchone()[0]
        assert "user: pesan lama" in saved and "agent: jawaban lama" in saved
        # A resumed transcript can exceed ratatui's 16-bit scroll offset.
        with db:
            rows.insert(0, dict(row, id="long", title="Long history"))
            db.execute("UPDATE kv SET value=? WHERE key=?", (json.dumps(rows), index))
            db.execute("INSERT INTO kv VALUES (?,?)", ("vanta-agent-history-long",
                       json.dumps([dict(role="agent", text="old line\n" * 66000 + "latest reply")])))
        start("resume")
        wait_for("Lanjutkan thread")
        send("Enter")
        wait_for("latest reply")
        wait_for("Siap")
        send("PageUp")
        wait_for("old line", absent="latest reply")
        send("PageDown", "still responsive")
        assert "latest reply" in wait_for("still responsive")
        send("Enter")
        wait_for("Tulis pesan")
        wait_for("Siap")
        send("again", "Enter")
        wait_for("2 again")
        send("/resume", "Enter")
        wait_for("Lanjutkan thread")
        send("Enter")
        wait_for("2 again", absent="Lanjutkan thread")
        wait_for("Siap")
        send("C-q")
        wait_for("bash-")

        tmux("resize-window", "-x", "98", "-y", "26")
        start("chat", "pi")
        wait_for("mini")
        send("/")
        wait_for("Tab lengkapi")
        send("a")
        screen = wait_for("Pilih agent", absent="Ganti model sesi")
        assert "/activity" in screen
        send("Down", "Tab")
        wait_for("/agent", absent="Tab lengkapi")
        send(*(["BSpace"] * len("/agent ")))
        wait_for("Tulis pesan")
        send("/", "Enter")
        wait_for("Cari  ")
        send("inspect")
        wait_for("Inspect project")
        send("Enter")
        wait_for("/inspect", absent="Cari  ")
        hold = project / "hold-response"
        hold.touch()
        send("project", "Enter")
        screen = wait_for("completed  Read files")
        assert screen.index("Bekerja") > screen.index("/inspect project")
        assert "1 tool" in screen
        check_footer(screen, "Pi", "mini", project)
        assert "400/8000 token" in screen.splitlines()[-2], screen
        send("/ins")
        wait_for("Inspect project", absent="Ganti model sesi")
        send("Escape")
        wait_for("/ins", absent="Tab lengkapi")
        send("BSpace", "Tab")
        wait_for("/inspect", absent="Tab lengkapi")
        send(*(["BSpace"] * len("/inspect ")))
        wait_for("Tulis pesan")
        send("C-t")
        activity = wait_for("Aktivitas sesi")
        assert "400/8000 token" in activity
        assert "Review files" in activity and "completed  Read files" in activity, activity
        send("Tab")
        timeline = wait_for("Waktu sejak awal")
        assert timeline.index("pending  Read files") < timeline.index("completed  Read files")
        send("Tab")
        wait_for("Aktivitas sesi")
        send("Escape")
        send("first", "Enter", "remove", "Enter", "second", "Enter")
        wait_for("Antrean (3)")
        send("C-g")
        wait_for("3  second")
        send("Down", "Delete")
        wait_for("2  second", absent="2  remove")
        send("e")
        wait_for("Antrean (1)", absent="Antrean pesan")
        send("-edited", "Enter")
        wait_for("Antrean (2)")
        hold.unlink()
        screen = wait_for("3 second-edited", absent="Antrean (")
        assert "2 first" in screen and "Selesai" in screen, screen
        send("/timeline", "Enter")
        wait_for("◆ second-edited")
        send("Escape")
        wait_for("Tulis pesan", absent="Waktu sejak awal")
        send("/mo", "Tab", "Enter")
        wait_for("Model sesi")
        send("zzz")
        wait_for("Tidak ada hasil")
        send("BSpace", "BSpace", "BSpace", "large", "Enter")
        check_footer(wait_for("maxi", absent="Model sesi"), "Pi", "maxi", project)
        send("ok", "Enter")
        wait_for("4 ok")
        send("wait-cancel", "Enter")
        wait_for("Berpikir")
        send("later", "Enter", "priority", "Enter")
        wait_for("Antrean (2)")
        send("Escape")
        wait_for("Antrean dijeda (2)")
        send("/queue", "Enter")
        wait_for("2  priority")
        send("Down", "Enter")
        screen = wait_for("7 later", absent="Antrean (")
        assert "6 priority" in screen, screen
        hold.touch()
        send("/inspect project", "Enter")
        # Same toolCallId as the first turn must count again.
        wait_for("1 tool · completed  Read files")
        send("fail-turn", "Enter", "keep", "Enter")
        wait_for("Antrean (2)")
        send("unsent draft")
        hold.unlink()
        assert "unsent draft" in wait_for("Antrean dijeda (1)")
        send(*(["BSpace"] * len("unsent draft")))
        send("C-g")
        wait_for("1  keep")
        send("Delete")
        wait_for("Belum ada entri")
        send("Escape")
        wait_for("Tulis pesan", absent="Antrean dijeda")
        send("C-r")
        wait_for("Lanjutkan thread")
        send("desktop", "Enter")
        wait_for("jawaban lama")
        send("C-q")
        wait_for("bash-")

        start("chat", "pi")
        intro = wait_for("Siap")
        assert "⠱⣦⣀" in intro and "⠻⣦⣒⣴⠟" in intro, intro
        hold.touch()
        send("scroll-stream", "Enter")
        wait_for("stream row 39")
        # Mouse movement and scrolling must not advance the 80 ms spinner clock.
        started = time.monotonic()
        frames = []
        for i in range(24):
            report = f"\x1b[<35;{12 + i % 2};8M"
            tmux("send-keys", "-H", *(f"{byte:02x}" for byte in report.encode()))
            wheel(i % 2 == 0)
            screen = tmux("capture-pane", "-p")
            status = next(line for line in screen.splitlines() if "Bekerja " in line)
            frames.append(status.split()[0])
            time.sleep(0.01)
        elapsed = time.monotonic() - started
        changes = sum(a != b for a, b in zip(frames, frames[1:]))
        print(f"Spinner under mouse input: {changes} changes in {elapsed:.3f}s")
        assert 0 < changes <= 2 + int(elapsed / 0.08), (changes, elapsed, frames)
        wheel(True)
        wait_for("Ctrl+End terbaru", absent="stream row 39")
        wheel(False)
        wait_for("stream row 39", absent="Ctrl+End terbaru")
        send("Up")
        wait_for("Ctrl+End terbaru")
        send("Down")
        wait_for("stream row 39", absent="Ctrl+End terbaru")
        send("PageUp")
        before = wait_for("stream row 10", absent="stream row 39")
        hold.unlink()
        after = wait_for("Siap", absent="end of stream")
        assert before.splitlines()[1:20] == after.splitlines()[1:20], (before, after)
        send("End")
        wait_for("end of stream")
        send("draft")
        wheel(True)
        wait_for("Ctrl+End terbaru", absent="end of stream")
        send("C-End")
        assert "draft" in wait_for("end of stream", absent="Ctrl+End terbaru")
        assert mouse_capture()
        send("F2")
        assert "draft" in wait_for("F2/Esc kembali")
        assert not mouse_capture()
        send("PageUp")
        wait_for("stream row 25", absent="end of stream")
        send("PageDown")
        wait_for("end of stream")
        send("F2")
        assert "draft" in wait_for("Seret salin")
        assert mouse_capture()
        wheel(True)
        wait_for("Ctrl+End terbaru", absent="end of stream")
        send("C-q")
        wait_for("bash-")

        start("chat", "pi")
        wait_for("Siap")
        hold.touch()
        send("format-stream", "Enter")
        formatted = ("  Memeriksa proyek.\n\n  Berkas ditemukan.\n\n  Langkah berikutnya.\n\n"
                     "  Hasil\n  • Lulus\n  ╭─ py\n      run()\n  ╰─")
        live = wait_for("run()")
        assert "Bekerja" in live and formatted in live, live
        send("F2")
        frozen = wait_for("F2/Esc kembali")
        assert not mouse_capture()
        hold.unlink()
        deadline = time.monotonic() + 10
        while not db.execute("SELECT 1 FROM kv WHERE key LIKE 'agent-history/%' AND value LIKE '%Berkas ditemukan%'").fetchone():
            assert time.monotonic() < deadline
            time.sleep(0.05)
        assert tmux("capture-pane", "-p") == frozen
        send("Escape")
        done = wait_for("Selesai")
        assert mouse_capture()
        assert formatted in done, done
        assert "1 tool · 321 token" in done, done
        send("C-q")
        wait_for("bash-")
        start("resume")
        wait_for("Lanjutkan thread")
        send("format-stream", "Enter")
        resumed = wait_for("run()", absent="Lanjutkan thread")
        assert formatted in resumed and "◇ 321 token" in resumed, resumed
        send("C-q")
        wait_for("bash-")

        start("chat", "pi")
        wait_for("Siap")
        for prompt, tokens in [("tokens-stream", "76"), ("tokens-parts", "100"),
                               ("tokens-context", "—"), ("tokens-quota", "1234"),
                               ("tokens-zero", "0")]:
            send(prompt, "Enter")
            screen = wait_for(f"0 tool · {tokens} token")
            assert f"0 tool · {tokens} token" in screen.split(prompt)[-1], screen
        send("C-q")
        wait_for("bash-")

        start("chat", "pi")
        wait_for("Siap")
        send("/image test", "Tab", "Enter")
        wait_for("tidak mendukung gambar")
        send("C-q")
        wait_for("bash-")

        (project / "image-enabled").touch()
        start("chat", "pi")
        wait_for("Siap")
        send("/image test")
        wait_for("test image.png")
        send("Tab", "Enter")
        wait_for("1 gambar")
        send("/detach", "Enter")
        wait_for("Ctrl+J baris baru", absent="1 gambar")
        hold.touch()
        send("/inspect project", "Enter")
        wait_for("completed  Read files")
        send("/image test", "Enter")
        wait_for("1 gambar")
        send("test-composer @age")
        wait_for("@agent.py")
        send("Tab", "C-j", "$dem")
        wait_for("Demo skill")
        send("Tab", "Enter")
        wait_for("Antrean (1)")
        assert not (project / "prompt.json").exists()
        hold.unlink()
        screen = wait_for("tebal dan miring dengan kode")
        blocks = json.loads((project / "prompt.json").read_text())
        assert "test-composer @agent.py \n$demo" in blocks[0]["text"], blocks[0]
        assert blocks[1]["type"] == "image" and blocks[1]["mimeType"] == "image/png"
        assert base64.b64decode(blocks[1]["data"]) == (project / "test image.png").read_bytes()
        assert {b["name"] for b in blocks if b["type"] == "resource_link"} == {"agent.py", "SKILL.md"}
        row, line = next((i, line) for i, line in enumerate(screen.splitlines(), 1) if "tebal dan" in line)
        x = line.index("tebal") + 1
        report = f"\x1b[<0;{x};{row}M\x1b[<32;{x+4};{row}M\x1b[<0;{x+4};{row}m"
        tmux("send-keys", "-H", *(f"{byte:02x}" for byte in report.encode()))
        wait_for("Teks disalin")
        assert (root / "copied").read_text() == "tebal"
        assert mouse_capture()
        send("Escape")
        wait_for("Seret salin", absent="Teks disalin")
        report = f"\x1b[<0;{x+4};{row}M\x1b[<32;{x};{row}M\x1b[<0;{x};{row}m"
        tmux("send-keys", "-H", *(f"{byte:02x}" for byte in report.encode()))
        wait_for("Teks disalin")
        assert (root / "copied").read_text() == "tebal"
        send("C-q")
        wait_for("bash-")

        # Slash suggestions, the dedicated picker and /help share the skill list.
        (project / "prompt.json").unlink()
        start("chat", "pi")
        wait_for("Siap")
        send("/")
        wait_for("/skills  Pilih skill")
        send("Down", "Enter")
        screen = wait_for("$inspect  [Skill]")
        assert "$model  [Skill]" in screen and "/demo  [Skill]" in screen
        send("dem", "Enter")
        wait_for("/demo", absent="Cari  ")
        send(*(["BSpace"] * len("/demo ")), "/help", "Enter")
        wait_for("Cari  ")
        send("demo")
        wait_for("/demo  [Skill]")
        send("Enter")
        wait_for("/demo", absent="Cari  ")
        send(*(["BSpace"] * len("/demo ")), "/dem")
        wait_for("/demo  [Skill]")
        send("Enter")
        wait_for("/demo", absent="Tab lengkapi")
        assert not (project / "prompt.json").exists()
        send("test-composer", "Enter")
        wait_for("tebal dan miring dengan kode")
        blocks = json.loads((project / "prompt.json").read_text())
        assert 'Use the skill "demo"' in blocks[0]["text"] and blocks[0]["text"].endswith("test-composer")
        assert len(blocks) == 2 and blocks[1]["uri"] == (skill / "SKILL.md").as_uri(), blocks
        send("/ins")
        wait_for("Inspect project", absent="Conflict inspect")
        send("Tab", "project", "Enter")
        wait_for("2 /inspect project")
        send("C-q")
        wait_for("bash-")

        (project / "legacy-model").touch()
        start("chat", "pi")
        wait_for("mini")
        send("/model", "Enter")
        wait_for("Model sesi")
        send("Down", "Enter")
        check_footer(wait_for("maxi", absent="Model sesi"), "Pi", "maxi", project)
        send("C-q")
        wait_for("bash-")
    finally:
        tmux("kill-server")
        db.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        smoke(Path(directory))
    print("Agent TUI smoke test passed")
