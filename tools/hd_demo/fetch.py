import json, os, sys, subprocess
def get(url, path=None):
    if path: subprocess.run(["curl","-sfL","-o",path,url],check=True)
    else: return subprocess.run(["curl","-sfL",url],check=True,capture_output=True).stdout
root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "hd-src", "dl")
for n in sys.argv[1:]:
    g = json.loads(get(f"https://api.polyhaven.com/files/{n}"))["gltf"]["2k"]["gltf"]
    out = os.path.join(root, n); os.makedirs(out, exist_ok=True)
    get(g["url"], os.path.join(out, f"{n}.gltf"))
    for rel, f in g["include"].items():
        p = os.path.join(out, rel); os.makedirs(os.path.dirname(p), exist_ok=True)
        if not os.path.exists(p): get(f["url"], p)
    print(n, "ok", flush=True)
