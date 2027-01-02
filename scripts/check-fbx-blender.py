"""Import Muslin's committed binary FBX fixtures in headless Blender.

Run inside Blender:
    blender --background --factory-startup --python scripts/check-fbx-blender.py -- <fixture-dir> [json-out]

Prints one JSON result line and exits non-zero when an expected fixture does
not import or a count is missing.
"""

import json
import os
import sys

import bpy

FIXTURES = [
    "mesh_v31.fbx",
    "rigmesh_v31.fbx",
    "euler_only_v31.fbx",
    "bad_offsets_v31.fbx",
]


def parse_args():
    argv = sys.argv
    argv = argv[argv.index("--") + 1 :] if "--" in argv else []
    fixture_dir = argv[0] if argv else "examples/fbx"
    out_path = argv[1] if len(argv) > 1 else None
    return fixture_dir, out_path


def check_one(path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    try:
        bpy.ops.import_scene.fbx(filepath=path)
    except Exception as exc:  # noqa: BLE001 - report the importer refusal as data
        return {"ok": False, "error": str(exc)}
    meshes = [obj for obj in bpy.data.objects if obj.type == "MESH"]
    arms = [obj for obj in bpy.data.objects if obj.type == "ARMATURE"]
    return {
        "ok": True,
        "objects": len(bpy.data.objects),
        "meshes": len(meshes),
        "vertices": sum(len(obj.data.vertices) for obj in meshes),
        "polygons": sum(len(obj.data.polygons) for obj in meshes),
        "armatures": len(arms),
        "bones": sum(len(arm.data.bones) for arm in arms),
        "vertex_groups": sum(len(obj.vertex_groups) for obj in meshes),
        "actions": len(bpy.data.actions),
        "action_ranges": [list(action.frame_range) for action in bpy.data.actions],
    }


def main():
    fixture_dir, out_path = parse_args()
    results = {}
    for name in FIXTURES:
        results[name] = check_one(os.path.join(fixture_dir, name))
    print("RESULT", json.dumps(results))
    if out_path:
        with open(out_path, "w", encoding="utf-8") as fh:
            json.dump(results, fh, indent=2)
            fh.write("\n")

    errors = []
    for name in ("mesh_v31.fbx", "rigmesh_v31.fbx", "euler_only_v31.fbx"):
        item = results[name]
        if not item.get("ok"):
            errors.append(f"{name} failed to import: {item.get('error')}")
        elif item["vertices"] == 0 or item["polygons"] == 0:
            errors.append(f"{name} imported no mesh geometry: {item}")
    rig = results["rigmesh_v31.fbx"]
    euler = results["euler_only_v31.fbx"]
    if rig.get("ok") and (rig["bones"] < 14 or rig["vertex_groups"] < 1 or rig["actions"] < 2):
        errors.append(f"rigmesh_v31.fbx lost skin or clips: {rig}")
    if euler.get("ok") and euler["actions"] < 2:
        errors.append(f"euler_only_v31.fbx lost clips: {euler}")
    if results["bad_offsets_v31.fbx"].get("ok"):
        errors.append("bad_offsets_v31.fbx was accepted; the corrupt-offset refusal is gone")
    if errors:
        for error in errors:
            print("FBX_BLENDER_CHECK_FAIL:", error, file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
