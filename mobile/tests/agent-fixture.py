#!/usr/bin/env python3
"""Offline app-server fixture for requests that require human decisions."""
import json
import sys

thread = "sample"
turn = "busy"
params = {"threadId": thread, "turnId": turn, "itemId": "edit"}


def send(**msg):
    print(json.dumps(msg), flush=True)


for line in sys.stdin:
    req = json.loads(line)
    method = req.get("method")
    if method == "initialized":
        continue
    if method is None:
        assert req["id"] == "review" and req["result"]["decision"] == "decline"
        send(method="item/completed", params=dict(params, item={
            "type": "fileChange", "id": "edit", "status": "declined",
            "changes": [{"path": "View.js", "diff": "+ test"}]}))
        continue
    result = {}
    if method == "thread/start":
        result = {"thread": {"id": thread, "cwd": req["params"]["cwd"]}}
    elif method == "turn/start":
        result = {"turn": {"id": turn}}
        send(method="turn/started", params=dict(params, **result))
        send(method="item/fileChange/requestApproval", id="review", params=params)
    elif method == "turn/steer":
        assert req["params"]["expectedTurnId"] == turn
        result = {"turnId": turn}
    elif method == "turn/interrupt":
        assert req["params"]["turnId"] == turn
        send(method="turn/completed", params=dict(params, turn={"id": turn}))
    else:
        assert method == "initialize"
    send(id=req["id"], result=result)
