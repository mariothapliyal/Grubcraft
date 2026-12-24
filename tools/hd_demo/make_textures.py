import json, os
from PIL import Image
root = os.path.dirname(os.path.abspath(__file__)); dl = os.path.join(root, "..", "..", "hd-src", "dl"); out = os.path.join(root, "..", "..", "hd-assets")
S = 2048
for i, n in enumerate(json.load(open(os.path.join(out, "props.json")))["sets"]):
    t = os.path.join(dl, n, "textures")
    load = lambda k: Image.open(os.path.join(t, f"{n}_{k}_2k.jpg")).resize((S, S), Image.LANCZOS)
    c = load("diff").convert("RGB")
    a = load("alpha").convert("L") if os.path.exists(os.path.join(t, f"{n}_alpha_2k.jpg")) else Image.new("L", (S, S), 255)
    c.putalpha(a)
    c.save(os.path.join(out, f"set{i}_c.png"))
    load("nor_gl").convert("RGB").convert("RGBA").save(os.path.join(out, f"set{i}_n.png"))
    if os.path.exists(os.path.join(t, f"{n}_arm_2k.jpg")):
        m = load("arm").convert("RGB")
    else:
        r = load("rough").convert("L")
        m = Image.merge("RGB", (Image.new("L", (S, S), 255), r, Image.new("L", (S, S), 0)))
    m.convert("RGBA").save(os.path.join(out, f"set{i}_m.png"))
    print(i, n)
