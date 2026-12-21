#!/usr/bin/env python3
"""Deterministic local stdio fixture. Reads and writes only JSON messages."""
import json
import sys
from pathlib import Path

codex = sys.argv[1:] == ["app-server"]
turn = 0

def emit(**payload):
    if not codex:
        payload["jsonrpc"] = "2.0"
    print(json.dumps(payload), flush=True)

for line in sys.stdin:
    msg = json.loads(line)
    method, params = msg["method"], msg["params"]
    if method in ("session/cancel", "turn/interrupt"):
        break
    if method == "initialized":
        continue
    key = msg["id"]
    if method == "initialize":
        if not codex:
            assert params["clientCapabilities"] == {}
        emit(id=key, result={"protocolVersion": 1})
    elif method == "thread/start":
        assert codex and params["ephemeral"] and params["approvalPolicy"] == "never"
        assert params["isolatedDynamicTools"] and params["dynamicTools"] == []
        assert params["environments"] == [] and params["sandbox"] == "read-only"
        emit(id=key, result={"thread": {"id": "private", "ephemeral": True},
                             "isolatedDynamicTools": True, "approvalPolicy": "never",
                             "sandbox": {"type": "readOnly", "networkAccess": False}})
    elif method == "session/new":
        assert params["mcpServers"] == [] and Path.cwd() == Path(params["cwd"])
        mode = "read-only"
        if sys.argv[1:] == ["acp"]:
            profile = json.loads(Path("opencode.json").read_text())
            mode = profile["default_agent"]
            assert profile["agents"][mode]["permissions"] == [
                {"action": "*", "resource": "*", "effect": "deny"}]
        emit(id=key, result={"sessionId": "private", "configOptions": [
            {"category": "mode", "currentValue": mode}]})
    elif method in ("turn/start", "session/prompt"):
        assert params["threadId" if codex else "sessionId"] == "private"
        prompt = params["input" if codex else "prompt"][0]["text"]
        data = json.loads(prompt.split("\n", 1)[1])
        question = data["question"]
        if question == "malformed":
            print("invalid", flush=True)
            continue
        if question == "failure":
            emit(id=key, error={"code": 500, "message": "sensitive-log"})
            continue
        if question == "permission":
            emit(id=123, method="session/request_permission", params={})
            continue
        turn += 1
        if codex:
            emit(id=key, result={"turn": {"id": str(key)}})
        parts = data["map"]["parts"]
        citation = "[part:" + parts[0]["id"] + "]" if parts else "no part shared"
        for text in [f"Turn {turn}. ", citation + " [part:svc:invented]"]:
            if codex:
                emit(method="item/agentMessage/delta",
                     params={"threadId": "private", "turnId": str(key), "delta": text})
            else:
                emit(method="session/update", params={"sessionId": "private",
                     "update": {"sessionUpdate": "agent_message_chunk",
                                "content": {"type": "text", "text": text}}})
            if question == "wait":
                break
        if question == "wait":
            continue
        if codex:
            emit(method="turn/completed", params={"threadId": "private",
                 "turn": {"id": str(key), "status": "completed"}})
        else:
            emit(id=key, result={"stopReason": "end_turn"})
    else:
        raise AssertionError("unexpected method")
