"""Exercise one synthetic desktopdemo worker on Linux. No login or profile arguments."""

import json
import math
import os
import socket
import time
from pathlib import Path


def request(op, **args):
    path = Path(os.environ["XDG_RUNTIME_DIR"]) / "cypher-desktopdemo" / "control.sock"
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(12)
        connection.connect(str(path))
        connection.sendall(
            json.dumps({"op": op, "args": args}, allow_nan=False).encode() + b"\n"
        )
        with connection.makefile("rb") as reply:
            return json.loads(reply.readline(2_000_001))


def require(ok, message):
    if not ok:
        raise RuntimeError(message)


def check():
    first = request("status")["result"]
    require(
        first.get("demo") is True and first.get("desktop") is True,
        "Refusing to move anything except a hosted demo",
    )
    instance = first["instance"]
    require(isinstance(instance, str) and instance, "Missing demo instance")
    require(not first["route"]["active"] and not first["moving"], "Demo already moving")

    # Pin every subsequent call, including cleanup, to the verified worker.
    def call(op, **args):
        answer = request(op, instance=instance, **args)
        require("result" in answer, f"{op} rejected by demo worker")
        return answer["result"]

    def wait_for(predicate):
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            state = call("status")
            if predicate(state):
                return state
            time.sleep(0.1)
        raise RuntimeError("Timed out waiting for demo movement")

    def leg(state):
        x, y, z = state["position"]
        target = x + 2.3 if x + 2.3 < 255.99 else x - 2.3
        return {
            "region": state["region"],
            "grid": state["grid"],
            "position": [target, y, z],
        }

    def start(point):
        route = call("route", points=[point])["route"]
        require(route["active"] and route["total"] == 1, "Walk did not start")
        return wait_for(lambda s: s["route"]["active"] and s["moving"])

    def idle(state):
        return not state["moving"] and not state["route"]["active"]

    point = leg(first)
    try:
        stale = request(
            "route", instance="00000000-0000-0000-0000-000000000000", points=[point]
        )
        require(stale.get("error") == "worker changed", "Stale instance accepted")
        foreign = request(
            "route", instance=instance, points=[point, {**point, "region": "Other"}]
        )
        require(
            foreign.get("error") == "Every waypoint must be in the current region"
            and idle(call("status")),
            "Invalid destination did not reject the entire route",
        )
        print("PASS stale worker and mixed-region rejection")

        start(point)
        arrived = wait_for(idle)
        distance = math.dist(arrived["position"][:2], point["position"][:2])
        require(
            arrived["route"]["reason"] == "Walk completed" and distance <= 1.001,
            "Demo failed to reach the waypoint",
        )
        print("PASS walking and arrival", round(distance, 3), "m from target")

        # The controller closes its socket after each request. The worker
        # must turn toward the second target even without a connected client.
        turn = leg(arrived)
        x, y, z = turn["position"]
        finish = {**turn, "position": [x, y + (3 if y < 253 else -3), z]}
        plan = call("route", points=[turn, finish])["route"]
        require(plan["active"] and plan["total"] == 2, "Two-leg route rejected")
        time.sleep(0.4)
        arrived = wait_for(idle)
        require(
            arrived["route"]["reason"] == "Walk completed"
            and arrived["route"]["current"] == 2
            and math.dist(arrived["position"][:2], finish["position"][:2]) <= 1.001,
            "Worker failed to complete the turn",
        )
        print("PASS two-leg walk with no persistent client connection")

        start(leg(arrived))
        call("stop")
        stopped = call("status")
        require(
            idle(stopped) and stopped["route"]["reason"] == "Stopped", "Stop failed"
        )
        print("PASS explicit stop")

        before = start(leg(stopped))
        north = before["position"][1] < 255
        call("walk", degrees=90 if north else -90, ms=400)
        after = wait_for(idle)
        dy = after["position"][1] - before["position"][1]
        require(
            after["route"]["reason"] == "Manual movement"
            and (dy if north else -dy) > 0.05,
            "Manual movement did not take over",
        )
        print("PASS manual override and expiry")
    finally:
        call("stop")


if __name__ == "__main__":
    check()
