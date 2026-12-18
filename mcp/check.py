"""Round-trip checks against the actual MCP stdio transport."""
import json
from pathlib import Path
import subprocess
import sys

proc = subprocess.Popen([sys.executable, str(Path(__file__).with_name("server.py"))],
                        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
def call(method, params=None, notify=False):
    request = {"jsonrpc": "2.0", "method": method, "params": params or {}}
    if not notify:
        request["id"] = 1
    print(json.dumps(request),file=proc.stdin,flush=True)
    if not notify:
        return json.loads(proc.stdout.readline())

try:
    assert "tools" in call("initialize", {"protocolVersion":"2025-06-18"})["result"]["capabilities"]
    call("notifications/initialized", notify=True)
    available = [t["name"] for t in call("tools/list")["result"]["tools"]]
    assert set(available)=={"mira_ui","mira_squad","mira_telemetry"}
    assert "error" in call("tools/call",{"name":"mira_ui","arguments":{"steps":["invalid"]}})
    for name in sys.argv[1:] or available:
        result=call("tools/call",{"name":name,"arguments":{}})["result"]
        data=json.loads(result["content"][0]["text"])
        print(json.dumps(data), flush=True)
        assert not result["isError"] and data["ok"]
finally:
    proc.stdin.close()
    proc.wait(timeout=10)
