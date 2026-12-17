"""Linux smoke test for the release binary. Run with python3 scripts/test-agent-cli.py."""

import json
import os
from pathlib import Path
import pty
import select
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time


def mock_agent():
    def send(**fields):
        print(json.dumps(dict(jsonrpc="2.0", **fields)), flush=True)

    def update(kind, **fields):
        send(method="session/update", params={"sessionId": "test", "update": dict(sessionUpdate=kind, **fields)})

    def options(model):
        return [dict(id="engine", category="model", type="select", currentValue=model,
                     options=[dict(group="mock", options=[dict(name="Small", value="mini"),
                                                          dict(name="Large", value="maxi")])])]

    legacy = Path("legacy-model").exists()
    turns = 0
    for line in sys.stdin:
        request = json.loads(line)
        method = request["method"]
        result = {}
        if method == "initialize" and Path("image-enabled").exists():
            result = {"agentCapabilities": {"promptCapabilities": {"image": True}}}
        elif method == "session/new":
            assert request["params"]["mcpServers"] == []
            result = {"sessionId": "test"}
            if legacy:
                result["models"] = dict(currentModelId="mini", availableModels=[
                    dict(modelId="mini", name="Small"), dict(modelId="maxi", name="Large")])
            else:
                result["configOptions"] = options("mini")
            update("available_commands_update", availableCommands=[dict(name="inspect", description="Inspect project")])
        elif method == "session/set_config_option":
            assert not legacy and request["params"] == dict(sessionId="test", configId="engine", value="maxi")
            result = dict(configOptions=options("maxi"))
        elif method == "session/set_model":
            assert legacy and request["params"] == dict(sessionId="test", modelId="maxi")
        elif method == "session/prompt":
            turns += 1
            assert request["params"]["sessionId"] == "test"
            text = request["params"]["prompt"][0]["text"]
            if "test-composer" in text:
                Path("prompt.json").write_text(json.dumps(request["params"]["prompt"]))
                text = "**tebal** dan *miring* dengan `kode`"
            if text == "/inspect project":
                update("plan", entries=[dict(status="completed", content="Review files")])
                update("tool_call", toolCallId="a", title="Read files", status="pending")
                update("tool_call_update", toolCallId="a", status="completed")
                update("usage_update", used=400, size=8000)
                if Path("hold-response").exists():
                    deadline = time.monotonic() + 15
                    while Path("hold-response").exists():
                        assert time.monotonic() < deadline
                        time.sleep(0.04)
            if text == "tokens-stream":
                for count in (45, 76, 76):
                    update("usage_update", used=900, size=8000,
                           _meta={"usage": {"total_tokens": count}})
            if text == "tokens-parts":
                update("usage_update", used=910, size=8000, _meta={"usage": {"totalTokens": 999}})
                result = {"_meta": {"usage": {"input_tokens": 80, "output_tokens": 15,
                                             "cache_read_input_tokens": 5}}}
            if text == "tokens-context":
                update("usage_update", used=920, size=8000)
            if text == "tokens-quota":
                result = {"_meta": {"quota": {"token_count": {"total_tokens": 1234}}}}
            if text == "tokens-zero":
                result = {"usage": {"totalTokens": 0}}
            if text == "format-stream":
                update("agent_message_chunk", content={"text": "Memerik"})
                update("usage_update", used=100, size=8000)
                update("agent_message_chunk", content={"text": "sa proyek."})
                update("tool_call", toolCallId="fmt", title="Check", status="completed")
                update("agent_message_chunk", content={"text": "Berkas ditemukan.\n"})
                update("agent_thought_chunk", content={"text": "mock"})
                update("agent_message_chunk", messageId="a", content={"text": "\nLangkah "})
                update("agent_message_chunk", messageId="a", content={"text": "berikutnya."})
                update("agent_message_chunk", messageId="b", content={"text": "## Hasil\n- Lulus\n```py\n    run()\n```"})
                deadline = time.monotonic() + 15
                while Path("hold-response").exists():
                    assert time.monotonic() < deadline
                    time.sleep(0.04)
                send(id=request["id"], result={"stopReason": "end_turn",
                                               "usage": {"totalTokens": 321, "cachedReadTokens": 50}})
                continue
            if text == "scroll-stream":
                update("agent_message_chunk", messageId="progress", content={"text": "".join(
                    f"stream row {i:02d}\n" for i in range(40))})
                deadline = time.monotonic() + 15
                while Path("hold-response").exists():
                    assert time.monotonic() < deadline
                    time.sleep(0.04)
                update("agent_message_chunk", messageId="final",
                       content={"text": "wrapped " * 120 + "\nend of stream"})
                send(id=request["id"], result={"stopReason": "end_turn"})
                continue
            if text == "fail-turn":
                send(id=request["id"], error={"code": -32000, "message": "mock failure"})
                continue
            if text == "wait-cancel":
                update("agent_thought_chunk", content={"text": "mock"})
                assert json.loads(sys.stdin.readline())["method"] == "session/cancel"
                send(id=request["id"], result={"stopReason": "cancelled"})
                continue
            if text == "long":
                Path("child.pid").write_text(str(os.getpid()))
                time.sleep(60)
            elif text == "permission":
                send(id="perm", method="session/request_permission", params={
                    "toolCall": {"title": "mock"},
                    "options": [{"optionId": "yes", "name": "Allow"}],
                })
                outcome = json.loads(sys.stdin.readline())["result"]["outcome"]
                text = outcome.get("optionId", outcome["outcome"])
            send(method="session/update", params={"update": {
                "sessionUpdate": "agent_message_chunk",
                "content": {"text": f"{turns} {text}"},
            }})
        send(id=request["id"], result=result)


def test_cli(root):
    exe = Path(__file__).resolve().parents[1] / "src-tauri/target/release/vanta"
    env = dict(os.environ, XDG_CONFIG_HOME=str(root), DISPLAY="", WAYLAND_DISPLAY="",
               SHELL="/bin/bash")

    def run(*args, data=""):
        return subprocess.run([exe, "agent", *args], env=env, text=True, input=data,
                              capture_output=True, timeout=20, check=True).stdout.splitlines()

    assert "Codex\tCodex" in run("list")
    env.update(CODEX_HOME=str(root / "codex"), XDG_DATA_HOME=str(root))
    assert "Belum ada data" in run("quota", "codex")[0]
    sessions = root / "codex/sessions"
    sessions.mkdir(parents=True)
    limits = dict(limit_id="codex", primary=dict(window_minutes=300, used_percent=23),
                  secondary=dict(window_minutes=10080, used_percent=80, resets_at=1))
    (sessions / "test.jsonl").write_text(json.dumps(dict(payload=dict(type="token_count", rate_limits=limits))))
    assert run("quota", "Codex") == ["Codex · Sisa kuota 5h 77%", "  Sisa kuota 7d 100% · sudah reset"]
    agy = root / "agy"
    agy.write_text("""#!/bin/sh
echo '{"command":{"data":{"groups":[{"name":"Gemini","buckets":[{"window":"weekly","remaining_fraction":0.49}]}]}}}'
""")
    agy.chmod(0o755)
    env["PATH"] = str(root) + ":" + env["PATH"]
    assert run("quota", "Antigravity") == ["Antigravity · Sisa kuota Gemini · weekly 49%"]
    (root / "agent.py").write_bytes(Path(__file__).read_bytes())
    profile = dict(id="test", name="Mock", command="python3 agent.py mock", cwd=str(root))
    with sqlite3.connect(root / "vanta/vanta.db") as db:
        profiles = [profile, dict(id="work", name="Work", command="codex-acp", account="Work 1"),
                    dict(id="claude", name="Claude", command="claude-agent-acp")]
        db.execute("INSERT INTO kv VALUES (?, ?)", ("vanta-agent-profiles", json.dumps(profiles)))
        db.execute("INSERT INTO kv VALUES (?, ?)", ("vanta-claude-quota",
                   json.dumps({"claude": {"five_hour": {"utilization": 0.4}}})))
    assert run("quota") == ["Mock · Kuota belum didukung untuk agent ini",
                            "Work · Belum ada data kuota dari sesi agent", "Claude · Sisa kuota 5h 60%"]
    account = root / "id.okuru.vanta/codex-accounts/work-1"
    assert not account.exists()
    (account / "sessions").mkdir(parents=True)
    (account / "sessions/work.jsonl").write_bytes((sessions / "test.jsonl").read_bytes())
    assert run("quota", "work")[0] == "Work · Sisa kuota 5h 77%"
    assert run("chat", "Mock", "hello") == ["1 hello"]
    assert run("chat", "test", data="one\ntwo\n/exit\n") == ["1 one", "2 two"]
    assert run("chat", "Mock", data="permission\n1\n") == ["1 cancelled", "2 1"]

    master, slave = pty.openpty()
    try:
        with subprocess.Popen([exe, "agent", "chat", "Mock", "permission"], env=env,
                              stdin=slave, stderr=slave, stdout=subprocess.PIPE) as chat:
            try:
                seen = b""
                deadline = time.monotonic() + 20
                while b"Enter cancels" not in seen:
                    assert time.monotonic() < deadline and chat.poll() is None, seen
                    if select.select([master], [], [], 0.2)[0]:
                        seen += os.read(master, 4096)
                os.write(master, b"1\n")
                assert chat.communicate(timeout=10)[0].strip() == b"1 yes"
                assert chat.returncode == 0
            finally:
                if chat.poll() is None:
                    chat.send_signal(signal.SIGINT)
    finally:
        os.close(master)
        os.close(slave)

    with subprocess.Popen([exe, "agent", "chat", "Mock", "long"], env=env,
                          stdin=subprocess.DEVNULL, stderr=subprocess.PIPE) as chat:
        pidfile = root / "child.pid"
        try:
            deadline = time.monotonic() + 15
            while not pidfile.exists() or not pidfile.stat().st_size:
                assert time.monotonic() < deadline and chat.poll() is None
                time.sleep(0.05)
        finally:
            chat.send_signal(signal.SIGINT)
        assert chat.wait(timeout=10) == 130
        assert not Path("/proc", pidfile.read_text()).exists()


if __name__ == "__main__":
    if sys.argv[1:] == ["mock"]:
        mock_agent()
    elif sys.platform == "linux":
        with tempfile.TemporaryDirectory() as directory:
            test_cli(Path(directory))
        print("Agent CLI smoke test passed")
    else:
        sys.exit("This test requires Linux")
