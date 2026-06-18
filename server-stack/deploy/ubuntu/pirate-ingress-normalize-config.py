#!/usr/bin/env python3
"""Fix legacy sing-box configs: DB shorthand {"uuid":"…"} → inbound.users[]."""
from __future__ import annotations

import json
import sys
from pathlib import Path


def normalize_inbound(ib: dict) -> dict:
    if ib.get("users"):
        return ib
    typ = ib.get("type")
    if typ == "vless" and "uuid" in ib:
        user = {"uuid": ib.pop("uuid")}
        flow = ib.pop("flow", None)
        if flow is not None:
            user["flow"] = flow
        ib["users"] = [user]
    elif typ == "vmess" and "uuid" in ib:
        user = {"uuid": ib.pop("uuid")}
        if "alterId" in ib:
            user["alterId"] = ib.pop("alterId")
        elif "alter_id" in ib:
            user["alterId"] = ib.pop("alter_id")
        if "security" in ib:
            user["security"] = ib.pop("security")
        ib["users"] = [user]
    elif typ in ("trojan", "hysteria2") and "password" in ib:
        ib["users"] = [{"password": ib.pop("password")}]
    elif typ == "socks" and ("username" in ib or "password" in ib):
        ib["users"] = [
            {
                "username": ib.pop("username", ""),
                "password": ib.pop("password", ""),
            }
        ]
    return ib


def main() -> int:
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} <config.json>", file=sys.stderr)
        return 2
    path = Path(sys.argv[1])
    doc = json.loads(path.read_text(encoding="utf-8"))
    inbounds = doc.get("inbounds")
    if isinstance(inbounds, list):
        doc["inbounds"] = [normalize_inbound(ib) for ib in inbounds if isinstance(ib, dict)]
    path.write_text(json.dumps(doc, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
