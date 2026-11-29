"""Rebuild the Mise server image on CT 102 and redeploy the Portainer stack.

Portainer's API needs the stack's environment values re-sent on every update
(it won't keep them), and one of them is the Google desktop client secret.
This script copies them from the running `mise` container straight into the
update request, so they're never printed or written anywhere.

    python deploy/redeploy-server.py            # build image + redeploy
    python deploy/redeploy-server.py --no-build # redeploy only

Needs: ssh key ~/.ssh/id_ed25519_proxmox for pve-hp, and the Portainer API key
from the portainer MCP entry in ~/.claude.json.
"""

import json
import os
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request

PVE = "root@192.168.68.11"
KEY = os.path.expanduser("~/.ssh/id_ed25519_proxmox")
STACK_ID = 13
ENDPOINT_ID = 2
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))  # recipe-app


def ssh(cmd: str, input: bytes | None = None) -> str:
    r = subprocess.run(["ssh", "-i", KEY, PVE, cmd], input=input, capture_output=True)
    if r.returncode != 0:
        sys.exit(f"ssh failed: {r.stderr.decode(errors='replace')[-800:]}")
    return r.stdout.decode(errors="replace")


def build_image() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        tgz = os.path.join(tmp, "mise-src.tgz")
        with tarfile.open(tgz, "w:gz") as t:
            for crate in ("mise-core", "mise-server"):
                base = os.path.join(ROOT, "crates", crate)
                for dirpath, dirnames, files in os.walk(base):
                    dirnames[:] = [d for d in dirnames if d != "target"]
                    for f in files:
                        full = os.path.join(dirpath, f)
                        t.add(full, arcname=os.path.relpath(full, ROOT).replace(os.sep, "/"))
        with open(tgz, "rb") as fh:
            data = fh.read()
    print(f"Copying source to CT 102 ({len(data) // 1024} KB) and building the image…")
    ssh("cat > /tmp/mise-src.tgz && pct push 102 /tmp/mise-src.tgz /root/mise-src.tgz && rm /tmp/mise-src.tgz", input=data)
    out = ssh(
        "pct exec 102 -- bash -c 'rm -rf /root/mise-build && mkdir /root/mise-build && "
        "tar --no-same-owner -xzf /root/mise-src.tgz -C /root/mise-build && cd /root/mise-build && "
        "docker build -q -f crates/mise-server/Dockerfile -t mise-server:latest . 2>&1 | tail -3'"
    )
    print("Image:", out.strip().splitlines()[-1] if out.strip() else "(no output)")


def portainer() -> tuple[str, str]:
    cfg = json.load(open(os.path.expanduser("~/.claude.json"), encoding="utf-8"))
    env = cfg["mcpServers"]["portainer"]["env"]
    return env["PORTAINER_URL"].rstrip("/"), env["PORTAINER_API_KEY"]


def api(method: str, url: str, key: str, body: dict | None = None) -> bytes:
    req = urllib.request.Request(url, method=method, headers={"X-API-Key": key, "Content-Type": "application/json"})
    data = json.dumps(body).encode() if body is not None else None
    with urllib.request.urlopen(req, data=data, timeout=120) as r:
        return r.read()


def redeploy() -> None:
    base, key = portainer()
    stack = json.loads(api("GET", f"{base}/api/stacks/{STACK_ID}", key))
    names = [e["name"] for e in stack.get("Env") or []]
    compose = json.loads(api("GET", f"{base}/api/stacks/{STACK_ID}/file", key))["StackFileContent"]

    # Current values, read from the running container (never printed).
    raw = ssh("pct exec 102 -- docker inspect mise --format '{{json .Config.Env}}'")
    running = dict(e.split("=", 1) for e in json.loads(raw) if "=" in e)
    missing = [n for n in names if n not in running]
    if missing:
        sys.exit(f"running container lacks {missing}; not redeploying")
    env = [{"name": n, "value": running[n]} for n in names]

    print(f"Redeploying stack {stack['Name']} with {len(env)} settings kept…")
    api("PUT", f"{base}/api/stacks/{STACK_ID}?endpointId={ENDPOINT_ID}", key,
        {"StackFileContent": compose, "Env": env, "Prune": False, "PullImage": False})
    want = ssh("pct exec 102 -- docker images -q --no-trunc mise-server:latest").strip()
    for _ in range(30):
        time.sleep(2)
        have = ssh("pct exec 102 -- docker inspect mise --format '{{.Image}}'").strip()
        if have == want:
            print("Running the new image:", ssh("pct exec 102 -- docker ps --filter name=^mise$ --format '{{.Status}}'").strip())
            return
    sys.exit("container didn't switch to the new image within a minute; check Portainer")


if __name__ == "__main__":
    if "--no-build" not in sys.argv:
        build_image()
    redeploy()
