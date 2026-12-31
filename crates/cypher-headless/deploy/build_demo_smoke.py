"""Hosted Build through the same private socket as the browser controller.

Only use the dedicated desktopdemo instance in its default offline plaza.
Launch it with AURORA_DEMO=1 and CYPHER_DEMO_BUILD_SMOKE=1. This exercise
never accepts an object ID or a custom socket, and restores the six panels.
"""

import json
import time

import desktop_smoke as d


def check():
    state = d.status()
    if (
        state.get("demo") is not True
        or state.get("desktop") is not True
        or not state.get("instance")
    ):
        raise RuntimeError("Requires an isolated, active offline demo.")
    instance = state["instance"]

    def build(action, reject=False, **args):
        request = {
            "instance": instance,
            "preset": "offline-links",
            "action": action,
            **args,
        }
        response = json.loads(
            d.request("control.sock", {"op": "build", "args": request})
        )
        if reject:
            assert "error" in response and "result" not in response, (
                "Unexpected acceptance"
            )
            return {}
        value = response.get("result")
        if not isinstance(value, dict):
            raise TypeError(
                f"Offline Build refused {action}. Check the demo flags and default plaza."
            )
        return value

    def inspect(panel, parts):
        result = build("demo_link_pick", input={"panel": panel})
        obj = result["object"]
        assert (
            obj["editable"] and obj["links"] and not obj["changed"] and not obj["part"]
        )
        assert obj["parts"] == parts
        return result["target"]

    def commit(target, review, face=None):
        confirmation = {"target": target, "input": {"review": review["review"]}}
        action = "link_apply"
        if face is not None:
            confirmation["input"]["face"] = face
            action = "face_apply"
        build(action, reject=True, **confirmation)
        if d.status().get("instance") != instance:
            raise RuntimeError("Offline viewer changed.")
        receipt = build(action, enabled=True, **confirmation)
        for _ in range(30):
            reply = build("status", target=receipt["ticket"])
            if not reply.get("pending"):
                assert reply["confirmed"] is True
                break
            time.sleep(0.2)
        else:
            raise RuntimeError("No simulator confirmation. Do not retry the edit.")
        build(action, reject=True, enabled=True, **confirmation)

    def check_face():
        def read(target, index):
            reply = build("face_read", target=target, input={"face": index})
            assert reply["editable"] and reply["face"] == index
            assert set(reply["values"]) == {"rgb", "alpha", "glow", "fullbright"}
            return reply

        def check_values(actual, expected):
            assert (
                actual["rgb"] == expected["rgb"]
                and actual["fullbright"] == expected["fullbright"]
            )
            for key in ("alpha", "glow"):
                assert abs(actual[key] - expected[key]) <= 0.5 / 255 + 1e-6

        target = inspect(0, 1)
        before = read(target, 0)
        other = read(target, 1)
        build("face_read", target=target, input={"face": before["count"]}, reject=True)
        build(
            "face_review",
            target=target,
            input={"face": 0, "revision": before["revision"]},
            changes={"glow": 0.5},
            reject=True,
        )
        before = read(target, 0)
        selection = {"face": 0, "revision": before["revision"]}
        for bad in (
            {"rgb": [0, 0, 256]},
            {"alpha": 1.5},
            {"fullbright": 1},
            {"glow": -1},
            {"texture": True},
        ):
            build(
                "face_review", target=target, input=selection, changes=bad, reject=True
            )
        patch = {
            "rgb": [31, 143, 85],
            "alpha": 0.63,
            "fullbright": not before["values"]["fullbright"],
            "glow": 0.1,
        }
        for values in (patch, before["values"]):
            selection = {"face": 0, "revision": read(target, 0)["revision"]}
            review = build(
                "face_review", target=target, input=selection, changes=values
            )
            check_values(review["after"], values)
            commit(target, review, face=0)
            target = inspect(0, 1)
            check_values(read(target, 0)["values"], values)
            check_values(read(target, 1)["values"], other["values"])
        print(
            "PASS offline face validation, revision, scalar readback, unaffected adjacent face and restored controls"
        )

    def link(members):
        tokens = []
        for panel, count in members:
            target = inspect(panel, count)
            tokens.append(build("link_add", target=target)["token"])
        build(
            "link_review",
            target=target,
            input={"root": tokens[0], "others": tokens[:1]},
            reject=True,
        )
        review = build(
            "link_review",
            target=target,
            input={"root": tokens[0], "others": tokens[1:]},
        )
        total = sum(count for _, count in members)
        assert review["parts"] == total and not review["detached"]
        assert [row["token"] for row in review["roots"]] == tokens
        commit(target, review)
        inspect(members[0][0], total)

    def unlink(count, parts):
        target = inspect(0, count)
        build(
            "unlink_review",
            target=target,
            input={"all": True, "children": [1]},
            reject=True,
        )
        selection = {"children": parts} if parts else {"all": True}
        review = build("unlink_review", target=target, input=selection)
        detached = len(parts) if parts else count - 1
        assert review["parts"] == count - detached and review["detached"] == detached
        commit(target, review)
        inspect(0, count - detached)

    build("demo_link_pick", input={"panel": 6}, reject=True)
    for panel in range(6):
        inspect(panel, 1)
    check_face()
    link([(0, 1), (1, 1)])
    unlink(2, [1])
    link([(2, 1), (3, 1)])
    link([(0, 1), (1, 1), (2, 2), (4, 1), (5, 1)])
    unlink(6, [1, 3])
    unlink(4, [])
    for panel in range(6):
        inspect(panel, 1)
    print(
        "PASS offline hosted link, nested sources, individual/group/all unlink, explicit consent, stale review and restored standalone panels"
    )


if __name__ == "__main__":
    check()
