"""MIRA testing MCP, line-delimited JSON-RPC over stdio. No desktop driver."""
import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
STEPS = ["me", "squad", "orders", "settings", "register", "login", "ready", "sos", "support", "share", "cancel", "confirm", "stop",
         "orion", "all", "regroup", "send", "ack", "finish"]
CASES = {
    "mira_ui": ("mira-client", "headless::dashboard",
                "Exercise GPUI offscreen. Each call resets the demo. Optional ordered steps. "
                "Use squad, share and confirm or cancel, then stop after consent. Open orders before orion/all, regroup and send. Use ack before finish."),
    "mira_telemetry": ("mira-client", "game::",
                       "Check local readings using the official SDK mock, without the game."),
    "mira_squad": ("mira-server", "tests::",
                   "Check WebSocket isolation, orders, reconnection and token rotation in temporary SQLite."),
}

def tools():
    for name, (_, _, description) in CASES.items():
        properties = {}
        if name == "mira_ui":
            properties["steps"] = {"type": "array", "items": {"type": "string", "enum": STEPS},
                                   "minItems": 1, "maxItems": 32}
        yield {"name": name, "description": description,
               "inputSchema": {"type": "object", "properties": properties, "additionalProperties": False}}

def run(name, args):
    package, test, _ = CASES[name]
    if not isinstance(args, dict) or set(args) - ({"steps"} if name == "mira_ui" else set()):
        raise ValueError("Invalid arguments")
    env = os.environ.copy()
    env.pop("MIRA_TEST_STEPS", None)
    if "steps" in args:
        steps = args["steps"]
        if not isinstance(steps, list) or not 1 <= len(steps) <= 32 or any(s not in STEPS for s in steps):
            raise ValueError("Invalid UI steps")
        env["MIRA_TEST_STEPS"] = json.dumps(steps)
    protoc = ROOT / ".tools/python/protoc/data/bin/protoc.exe"
    if protoc.is_file():
        env.setdefault("PROTOC", str(protoc))
    cmd = ["cargo", "test", "--locked", "--profile", "desktop" if package == "mira-client" else "release",
           "-p", package]
    if os.name == "nt":
        env["RUSTFLAGS"] = "-C target-feature=+crt-static"
        cmd.extend(["--target", "x86_64-pc-windows-msvc", "--target-dir", "target/windows"])
    cmd.extend([test, "--", "--nocapture", "--test-threads=1"])
    result = subprocess.run(cmd, cwd=ROOT, env=env, stdin=subprocess.DEVNULL, capture_output=True,
                            timeout=1000, encoding="utf-8", errors="replace",
                            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    ok = result.returncode == 0 and "test result: ok." in result.stdout and "0 passed;" not in result.stdout
    report = {"ok": ok, "suite": name, "headless": True}
    if not ok:
        report["diagnostic"] = (result.stderr + result.stdout)[-4000:]
    else:
        report["checks"] = [s for s in result.stdout.splitlines() if s.startswith("test ") and "result:" not in s]
        if "MIRA_RESULT=" in result.stdout:
            report.update(json.loads(result.stdout.split("MIRA_RESULT=", 1)[1].splitlines()[0]))
            report["checks"] = ["headless::dashboard"]
    return {"content": [{"type": "text", "text": json.dumps(report, ensure_ascii=False)}], "isError": not ok}

def dispatch(request):
    if not isinstance(request, dict):
        return {"jsonrpc":"2.0","id":None,"error":{"code":-32600,"message":"Invalid request"}}
    if "id" not in request:
        return None
    reply = {"jsonrpc":"2.0", "id": request["id"]}
    method = request.get("method")
    params = request.get("params") or {}
    if method == "initialize":
        supported = ("2025-11-25","2025-06-18","2025-03-26","2024-11-05")
        version = params.get("protocolVersion")
        reply["result"] = {"protocolVersion": version if version in supported else supported[0],
                           "capabilities": {"tools": {}}, "serverInfo": {"name": "mira-tests", "version": "0.1.0"}}
    elif method == "ping":
        reply["result"] = {}
    elif method == "tools/list":
        reply["result"] = {"tools": list(tools())}
    elif method == "tools/call":
        try:
            reply["result"] = run(params["name"], params.get("arguments", {}))
        except (ValueError, KeyError, TypeError):
            reply["error"] = {"code": -32602, "message": "Unknown test or invalid arguments"}
        except (OSError, subprocess.TimeoutExpired) as exc:
            reply["result"] = {"isError": True, "content": [{"type": "text", "text": str(exc)}]}
    else:
        reply["error"] = {"code": -32601, "message": "Method not found"}
    return reply

if __name__ == "__main__":
    for raw in sys.stdin.buffer:
        try:
            response = dispatch(json.loads(raw))
        except (ValueError, TypeError, AttributeError):
            response = {"jsonrpc":"2.0","id":None,"error":{"code":-32700,"message":"Invalid JSON-RPC message"}}
        if response is not None:
            print(json.dumps(response, ensure_ascii=True), flush=True)
