#!/usr/bin/env python3
"""What each costly part of the picture costs a frame, on this graphics chip.

    scripts/shader-trials.py GRUBCRAFT [--frames N] [--only NAME,NAME] [--since REV] [ARGS...]

Runs the release build GRUBCRAFT as it is and with each thing taken out of the
shaders (GC_SHADERS), and prints how much shorter the median frame got. For
measuring only: the trials draw wrong. With --since it runs the shaders as they
were at the git commit REV instead, all of them and then file by file, which
says what each change since was worth. Each trial comes between two runs of the
game as it is and is held against the mean of them, for a chip slows down as it
warms. The passes' own times overlap on Apple's chips, so only the whole
frame's time says anything. ARGS go to the
game (the default is a start base on Ultra); the environment does too, so
GC_STAGE and the like work.
"""
import argparse
import os
import pathlib
import re
import subprocess
import sys
import tempfile

REPO = pathlib.Path(__file__).resolve().parent.parent
SHADERS = REPO / "crates/gc_render/src/shaders"
GAME = "--conquest four_teeth --seed 7 --players 4 --quality ultra".split()


def head(file, start, line):
    """`line` put first in the function whose first line begins `start`."""
    def do(t):
        at = t[file].index(start)
        end = t[file].index("{\n", at) + 2
        t[file] = t[file][:end] + "    " + line + "\n" + t[file][end:]
    return do


def swap(file, old, new, times=None):
    def do(t):
        n = t[file].count(old)
        assert n > 0 and times in (None, n), (file, old, n)
        t[file] = t[file].replace(old, new)
    return do


def skip(file, start, value):
    return head(file, start, f"if true {{ return {value}; }}")

TRIALS = {
    "ground-flat": [skip("world.wgsl", "fn fs_terrain(in", "vec4<f32>(0.1, 0.1, 0.05, 1.0)")],
    "ground-unlit": [swap("world.wgsl", "    return light_ground(in.world, m, pixel);\n}\n\n// ------------------------------------------------------- the kept ground",
                          "    return vec4<f32>(m.albedo * m.n.y, 1.0);\n}\n\n// ------------------------------------------------------- the kept ground", 1)],
    "ground-plain": [lambda t: t.__setitem__("world.wgsl", t["world.wgsl"].replace(
        "m = ground_material(in.world, dpx, dpy, h0);",
        "m = GroundMat(vec3<f32>(0.1, 0.1, 0.05), vec3<f32>(0.0, 1.0, 0.0), PLAIN_GROUND, 1.0, vec3<f32>(0.0), h0, false, false, 0.0, 0.0);", 1))],
    "noise-off": [skip("world.wgsl", "fn vnoise(p", "0.5"), skip("world.wgsl", "fn read_noise(p", "0.5")],
    "noise-worked-out": [skip("world.wgsl", "fn read_noise(p", "vnoise(p)")],
    "ground-textures-flat-lookups": [
        swap("world_ultra.wgsl", "uv, layer, ux, uy)", "uv, layer, ux * 0.0, uy * 0.0)"),
        swap("world_ultra.wgsl", "layer, turn * ux, turn * uy)", "layer, turn * ux * 0.0, turn * uy * 0.0)")],
    "shadow-reads-off": [skip("shadow_ultra.wgsl", "fn sunlight_taps(", "1.0")],
    "air-beams-off": [skip("shadow_ultra.wgsl", "fn shaft_light(", "vec3<f32>(0.0)")],
    "unseen-veil-off": [skip("world.wgsl", "fn veil(c", "c")],
    "models-flat": [skip("soldier_ultra.wgsl", "fn fs_soldier_textured_ultra(", "vec4<f32>(0.1, 0.1, 0.05, 1.0)")],
    "plants-unlit": [skip("plants.wgsl", "fn plant_light(", "vec4<f32>(color.rgb, 1.0)")],
    "blades-flat": [skip("grass.wgsl", "fn fs_blade(", "vec4<f32>(in.albedo, 1.0)")],
    "water-flat": [skip("water.wgsl", "fn fs_water(in", "vec4<f32>(0.05, 0.1, 0.1, 0.5)")],
    "smoothing-one-read": [skip("temporal.wgsl", "fn fs_temporal(", "textureLoad(drawn, vec2<i32>(in.uv * t.size.xy), 0)")],
}
# What the noise would cost with its corners read from a table (the marks' map
# stands in for one, so the values are wrong and the reads real): near the
# map's middle from the table, elsewhere worked out as now.
READ = """
//#if high
    let c = i + 64.0;
    if all(c >= vec2<f32>(0.0)) && all(c < vec2<f32>(2047.0)) {
        let k = textureGather(0, trample_map, soft_sampler, (c + 1.0) / 2048.0);
        return mix(mix(k.w, k.z, u.x), mix(k.x, k.y, u.x), u.y);
    }
//#endif
"""
NOISE_AT = "    let u = f * f * (3.0 - 2.0 * f);\n    // `hash2` of the four corners"
TRIALS["noise-read"] = [swap("world.wgsl", NOISE_AT, NOISE_AT.replace("\n", "\n" + READ, 1), 1)]
# As above and never worked out, to know what the choice costs.
TRIALS["noise-read-always"] = [swap("world.wgsl", NOISE_AT, NOISE_AT.replace("\n", "\n" + READ
    .replace("if all(c >= vec2<f32>(0.0)) && all(c < vec2<f32>(2047.0))", "if true"), 1), 1)]
TRIALS["clouds-off"] = [skip("world.wgsl", "fn clouds(xz", "1.0")]
TRIALS["contact-off"] = [skip("world.wgsl", "fn ground_contact(", "1.0")]
TRIALS["lamps-off"] = [skip("world.wgsl", "fn local_lights(", "vec3<f32>(0.0)")]
TRIALS["bounce-off"] = [skip("world.wgsl", "fn ground_bounce(", "vec3<f32>(0.0)")]
TRIALS["shade-off"] = [skip("world.wgsl", "fn ground_shade(", "1.0")]
TRIALS["factions-ground-off"] = [swap("world.wgsl", "if land.r > 0.05 && rock < 1.0 {", "if false {", 1)]
TRIALS["marks-off"] = [swap("world.wgsl", "if g.marks.z > 0.0 && g.fx.x < 5.5 {", "if false {", 1)]
PLAIN = "vec4<f32>(textureSampleLevel(src, src_sampler, in.uv, 0.0).rgb, 1.0)"
TRIALS |= {
    "composite-plain": [skip("post.wgsl", "fn fs_composite(in", PLAIN)],
    "glow-plain": [skip("post.wgsl", f"fn {f}(in", PLAIN) for f in
                   ("fs_bloom_prefilter_hq", "fs_bloom_down", "fs_bloom_up_hq")],
    "sky-plain": [skip("world.wgsl", "fn fs_sky(in", "vec4<f32>(0.3, 0.4, 0.5, 1.0)")],
    "past-one-read": [skip("temporal.wgsl", "fn past_at(", "textureSampleLevel(past, past_sampler, uv, 0.0) * 0.5")],
}
TRIALS["screen-plain"] = [f for k in ("composite-plain", "glow-plain", "sky-plain", "smoothing-one-read") for f in TRIALS[k]]
TRIALS["all-flat"] = [f for k in ("ground-flat", "models-flat", "plants-unlit", "blades-flat", "water-flat") for f in TRIALS[k]]

# Trials of flags or the environment in place of shaders.
OTHERS = {
    "no-smoothing": ({"GC_TEMPORAL": "0"}, []),
    "ground-only": ({}, ["--draw", "terrain"]),
    "no-ground": ({}, ["--draw", "blocks"]),
    "sky-only": ({}, ["--draw", "none"]),
}


def write_since(out, rev):
    """The trials of the shaders as they were at `rev`: their names."""
    old = {}
    for p in sorted(SHADERS.glob("*.wgsl")):
        was = subprocess.run(["git", "show", f"{rev}:{p.relative_to(REPO)}"],
                             cwd=REPO, capture_output=True, text=True)
        if was.returncode == 0 and was.stdout != p.read_text():
            old[p.name] = was.stdout
    trials = {"all of them as they were": old} | {f"old {f}": {f: t} for f, t in old.items()}
    for name, files in trials.items():
        (out / name).mkdir(parents=True)
        for f, t in files.items():
            (out / name / f).write_text(t)
    return list(trials)


def write(out):
    text = {p.name: p.read_text() for p in SHADERS.glob("*.wgsl")}
    for name, edits in TRIALS.items():
        trial = dict(text)
        for edit in edits:
            edit(trial)
        (out / name).mkdir(parents=True)
        changed = [f for f in trial if trial[f] != text[f]]
        assert changed, name
        for f in changed:
            (out / name / f).write_text(trial[f])


def median(game, frames, args, env, out):
    """The median frame of a run, in ms; None if it went wrong."""
    env = os.environ | env | {
        # Drawn to a picture nobody sees, so the screen's own pace and a
        # locked screen do not count.
        "GC_SHOT": f"{frames * 10}:{out / 'never.png'}",
        "GRUBCRAFT_SETTINGS": str(out / "settings.txt"),
    }
    run = subprocess.run(
        [game, *args, "--frames", str(frames), "--gpu-times", "--no-governor", "--no-audio"],
        env=env, cwd=REPO, capture_output=True, text=True)
    said = run.stdout + run.stderr
    found = re.search(r"^  frame +[\d.]+ +([\d.]+)", said, re.M)
    # (Shaders that no longer fit the program draw nothing, in no time.)
    wrong = re.search(r"^.*(?:GPU error|pipeline failed).*(?:\n.*){0,8}", said, re.M)
    if run.returncode != 0 or not found or wrong:
        print(wrong[0] if wrong else said[-600:])
        return None
    if os.environ.get("TRIALS_SAY"):
        print(said[said.rfind("  frame ") - 2500:][:4000], flush=True)
    return float(found[1])


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("game")
    p.add_argument("--frames", type=int, default=300)
    p.add_argument("--only", help="these trials alone, with commas")
    p.add_argument("--since", metavar="REV", help="the shaders as they were at this commit")
    a, args = p.parse_known_args()
    game = str(pathlib.Path(a.game).resolve())
    args = args or GAME
    with tempfile.TemporaryDirectory() as out:
        out = pathlib.Path(out)
        if a.since:
            trials = {name: ({"GC_SHADERS": name}, []) for name in write_since(out, a.since)}
        else:
            write(out)
            trials = {name: ({"GC_SHADERS": name}, []) for name in TRIALS} | OTHERS
        if a.only:
            trials = {name: trials[name] for name in a.only.split(",")}

        def run(env, more):
            env = {k: str(out / v) if k == "GC_SHADERS" else v for k, v in env.items()}
            return median(game, a.frames, args + more, env, out)

        # (The first run warms the chip and the shader cache.)
        run({}, [])
        whole = run({}, [])
        if whole is None:
            sys.exit("it does not run as it is")
        print(f"{'as it is':32} {whole:7.2f} ms", flush=True)
        for name, (env, more) in trials.items():
            got, after = run(env, more), run({}, [])
            if None in (got, after):
                print(f"{name:32}  failed", flush=True)
                continue
            plain, whole = (whole + after) / 2, after
            print(f"{name:32} {got:7.2f} ms  {got - plain:+6.2f} on {plain:.2f}", flush=True)


if __name__ == "__main__":
    main()
