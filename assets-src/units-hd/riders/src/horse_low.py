"""Low horse with UVs, weights and painted maps, from the dense sculpt. usage: horse_low.py OUTDIR [size]
Writes horse.npz (P N T U F W, 28+ horse joints by name) and per-coat maps: bay, chestnut, grey."""
import sys, os
sys.path[:0] = [os.path.dirname(__file__), '/tmp/w/assets-src/units-hd/src', '/tmp/w']
import numpy as np, trimesh
from PIL import Image
from scipy.spatial import cKDTree
from bake import *
from horse import HA, S
from quat import horse_weights

out, size = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 2048; os.makedirs(out, exist_ok=True)
z = np.load('/tmp/w/horse_hi.npz'); HV, HF = z['V'], z['F']; SX, SF, SU = z['SX'], z['SF'], z['SU']
st = trimesh.load('/tmp/ph/horse_head/horse_head_1k.gltf', force='mesh', process=False); SP = np.array(st.vertices)
hi = trimesh.Trimesh(HV, HF, process=False); HN = vnormals(HV, HF)
# more triangles for the head: simplify the two parts of the budget through a stretched copy
def stretch(V, inv=False):
    V = V.copy(); return V
v, f = simplify(HV, HF, 9200)
vm, F, U = unwrap(v, f, pad=6, res=size); V = v[vm]; N = vnormals(v, f)[vm]; T = tangents(V, N, U, F); print('low', len(F), len(V), 'uv use')
names, W = horse_weights(V)
# smooth the weights a little over the welded mesh
import scipy.sparse as sp
E = np.vstack([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]]); A = sp.coo_matrix((np.ones(len(E) * 2), (np.r_[E[:, 0], E[:, 1]], np.r_[E[:, 1], E[:, 0]])), (len(v),) * 2).tocsr(); A.data[:] = 1; A = sp.diags(1 / np.asarray(A.sum(1)).ravel()) @ A
w0 = np.zeros((len(v), W.shape[1])); w0[vm] = W
for _ in range(4): w0 = .5 * w0 + .5 * (A @ w0)
W = w0[vm]
np.savez(f'{out}/horse.npz', P=V, N=N, T=T, U=U, F=F, W=W, names=names)
fi, bc = raster(U, F, size); mask = fi >= 0; print('fill', mask.mean())
fm, bm = fi[mask], bc[mask]; P = lerp(V, F, fm, bm); NN = nz(lerp(N, F, fm, bm)); TT = lerp(T, F, fm, bm)
# dense surface under each texel
smp, sf = trimesh.sample.sample_surface(hi, 2500000, seed=2); d, i = cKDTree(smp).query(P, workers=4)
b = trimesh.triangles.points_to_barycentric(HV[HF[sf[i]]], smp[i]); nh = nz((HN[HF[sf[i]]] * b[..., None]).sum(1)); bad = (nh * NN).sum(1) < .1; nh[bad] = NN[bad]
ao = occlusion(P, nh, hi, rays=32, dist=.4)
# statue detail on the head: its own scanned normals, carried through the bend
ss, si = trimesh.sample.sample_surface(trimesh.Trimesh(SX, SF, process=False), 900000, seed=3); ds, j = cKDTree(ss).query(P, workers=4, distance_upper_bound=.03); on = np.isfinite(ds) & (ds < .022) & (P[:, 2] > .78) & (P[:, 1] > .55); j = np.where(on, j, 0)
bs = trimesh.triangles.points_to_barycentric(SX[SF[si[j]]], ss[j]); sp0 = (SP[SF[si[j]]] * bs[..., None]).sum(1); suv = (SU[SF[si[j]]] * bs[..., None]).sum(1)
nm = np.asarray(Image.open('/tmp/ph/horse_head/textures/horse_head_nor_gl_1k.jpg').convert('RGB')).astype(float) / 127.5 - 1
SN = vnormals(SX, SF); su = SU.copy(); su[:, 1] = 1 - su[:, 1]; STn = tangents(SX, SN, su, SF); sn = nz((SN[SF[si[j]]] * bs[..., None]).sum(1)); stt = (STn[SF[si[j]]] * bs[..., None]).sum(1)
q = nm[np.clip(((1 - suv[:, 1]) * nm.shape[0]).astype(int), 0, nm.shape[0] - 1), np.clip((suv[:, 0] * nm.shape[1]).astype(int), 0, nm.shape[1] - 1)]
t = nz(stt[:, :3] - sn * (stt[:, :3] * sn).sum(1, keepdims=True)); bb = np.cross(sn, t) * np.sign(stt[:, 3:]); ns = nz(t * q[:, :1] + bb * q[:, 1:2] + sn * q[:, 2:])
k = np.clip((P[:, 2] - 1.08) / .12, 0, 1) * on * ((ns * NN).sum(1) > .15) * np.clip((.012 - ds) / .006, 0, 1); k = np.nan_to_num(k)[:, None]; nh = nz(nh * (1 - k) + ns * k)
# ---- masks
sx, sy, sz = sp0.T; crest = np.interp(sz, [-.075, -.050, -.03, 0, .03, .07, .10], [.20, .235, .300, .345, .368, .380, .392])
mane = on & (sz < .097) & ((sy > crest) | ((sx < -.046 - .35 * np.maximum(.26 - sy, 0)) & (sy > .215) & (sz < .07)) | ((sz < -.068) & (sy > .195))) & ~((np.abs(sx) > .017) & (sz > .082)); fore = on & (sz > .09) & (sz < .139) & (sx < .010) & (sy > .366 - .25 * np.minimum(sx, 0) * -1) & ~((np.abs(np.abs(sx) - .027) < .012) & (sy > .388))
def soft(m, r): return gaussian_filter3(m, r)
tl = (P[:, 2] < -.385) & (np.abs(P[:, 0]) < .105) & (P[:, 1] > -.45) & (np.abs(P[:, 0]) < .105)
tl &= ~((np.abs(P[:, 0]) > .075) & (P[:, 2] > -.42)); hair = (mane | fore | tl).astype(float)
hair = hair * 1.0
x, y, zc = P.T; hoof = np.clip((-.703 - y) / .006, 0, 1); eye = np.exp(-((np.abs(sx) - .0365) ** 2 / .012 ** 2 + (sy - .3475) ** 2 / .0052 ** 2 + (sz - .1385) ** 2 / .0075 ** 2) * 1.6) * on; eye = np.clip((eye - .30) / .12, 0, 1)
# ---- hair flow: back along the trunk, down the legs, along the locks
leg = np.clip((.18 - y) / .15, 0, 1)[:, None]; nk = np.clip((zc - .95) / .15, 0, 1)[:, None] * (1 - leg)
fl = np.array([0, -.35, -.94]) * (1 - leg) * (1 - nk) + np.array([0, -1, -.05]) * leg + np.array([0, -.75, -.66]) * nk; fl = np.where(hair[:, None] > .5, np.where(tl[:, None], [0, -1, -.05], [-.55, -.25, -.80]), fl)
fl = nz(fl - nh * (fl * nh).sum(1, keepdims=True)); cr = np.cross(nh, fl); a, c = (P * fl).sum(1), (P * cr).sum(1); h3 = (P * nh).sum(1)
def fur(s, l, seed): return noise(np.stack([a / l + seed, c / s + 3 * seed, h3 / .03 + seed], 1))
wob = fbm(P * 9) * .02; c0 = c; c = c + wob * .3
f1, f2, lock = fur(.0024, .035, 1.7), fur(.005, .07, 5.1), fur(.009, .30, 2.2); strand = fur(.0032, .30, 7.7)
big = fbm(P * 4.0 + 5, 4); mid = fbm(P * 14 + 2, 4)
furh = np.where(hair > .5, strand * .7 + lock * .9, (f1 * .35 + f2 * .3)) * (1 - hoof) * (1 - eye)
# bump from the height, by finite differences in the image
H = np.zeros((size, size), 'f4'); H[mask] = furh; H = fill(H, mask); gy, gx = np.gradient(H)
tn = encode(nh, NN, TT); amp = np.where(hair > .5, 1.1, .42)
tn[:, 0] -= gx[mask] * amp; tn[:, 1] += gy[mask] * amp; tn = nz(tn); I = np.full((size, size, 3), [.5, .5, 1.], 'f4'); I[mask] = tn * .5 + .5; Image.fromarray((fill(I, mask) * 255 + .5).astype('u1')).save(f'{out}/horse_normal.png')
rough = np.where(hair > .5, .50 + .22 * (1 - strand), .68 + .22 * (f2 - .5) + .10 * (big - .5)); muzz = np.clip((sz - .185) / .03, 0, 1) * on; rough = rough * (1 - muzz * .15); rough = rough * (1 - hoof) + hoof * (.45 + .3 * mid); rough = rough * (1 - eye) + .06 * eye
aoo = np.clip(ao * 1.15, 0, 1) ** 1.1 * (1 - .35 * np.where(hair > .5, 1 - lock, 0)); I[mask] = np.stack([aoo, np.clip(rough, .04, 1), 0 * ao], 1); Image.fromarray((fill(I, mask) * 255 + .5).astype('u1')).save(f'{out}/horse_orm.png')
lo_leg = np.clip((-.12 - y + .12 * (big - .5)) / .16, 0, 1); belly = np.clip((-nh[:, 1] + .1) / .9, 0, 1) * np.clip((y - .05) / .2, 0, 1); ear = np.clip((sy - .385) / .02, 0, 1) * on * (np.abs(sx) > .015); wh = np.clip((mid - .52) / .05, 0, 1)
lin = lambda h: (np.array([int(h[i:i + 2], 16) for i in (0, 2, 4)]) / 255.)
COAT = dict(  # body, deep, light, points, hair, how black the legs go
    bay=('46301f', '2a1a11', '6e4e34', '17110e', '14100e', 1.0), chestnut=('75492c', '4a2b1a', '98704a', '5a2e18', '8a5a30', .35), grey=('a9a59d', '6d6a66', 'd2cec4', '4a4745', '8f8b84', .75), white=('dcd6ca', 'b9b1a4', 'f3eee4', '8d8379', 'e6e0d3', .30))
for nme, (b0, dk, lt, pt, hr, lg) in COAT.items():
    b0, dk, lt, pt, hr = map(lin, (b0, dk, lt, pt, hr)); C = b0 + (lt - b0) * (np.clip(belly * .6 + (big - .45) * .7, 0, .8))[:, None]; top = np.clip((nh[:, 1] - .2) * .7 + (.5 - big) * .8, 0, .75)[:, None]; C = C * (1 - top) + dk * top
    if nme == 'grey':
        dap = np.abs(fbm(P * 17, 2) - .5) * 5; C = C * (.78 + .30 * np.clip(dap, 0, 1) * np.clip((y - .1) / .3, 0, 1))[:, None]
    C = C * (.80 + .22 * f1 + .16 * f2)[:, None]; m = np.clip(lo_leg * lg + ear * .6 * lg, 0, 1)[:, None]; C = C * (1 - m) + pt * (.8 + .5 * f1)[:, None] * m
    m = muzz[:, None] * .85; C = C * (1 - m) + np.array([.13, .10, .09]) * m
    if nme == 'chestnut':     # a blaze and one white sock
        bl = on * (np.abs(sx + .002) < .0085 + .004 * mid) * (sz > .118) * (nh[:, 1] > .2) * (hair < .5); C = np.where(bl[:, None] > 0, [.80, .76, .70], C); sk = ((zc < -.2) & (x > 0) & (y < -.45 + .1 * (mid - .5))) * 1.; C = np.where(sk[:, None] > 0, np.array([.74, .69, .61]) * (.8 + .3 * f1)[:, None], C)
    hc = hr * (.45 + .75 * strand + .45 * lock)[:, None]; C = np.where(hair[:, None] > .5, hc, C)
    ho = np.array([.20, .165, .13]) * (.65 + .6 * noise(np.stack([x * 4, y * 160, zc * 4], 1)))[:, None]; C = C * (1 - hoof[:, None]) + ho * hoof[:, None]
    mud = np.clip((-.50 - y) / .30, 0, 1) * np.clip((fbm(P * 26 + 9, 3) - .42) * 5, 0, 1) * .75; C = C * (1 - mud[:, None]) + np.array([.27, .215, .155]) * (.7 + .5 * mid)[:, None] * mud[:, None]
    C = C * (1 - eye[:, None]) + np.array([.035, .02, .012]) * eye[:, None]; C = C * (.55 + .45 * np.clip(ao * 1.2, 0, 1))[:, None]
    I[mask] = np.clip(C, 0, 1); Image.fromarray((fill(I, mask) * 255 + .5).astype('u1')).save(f'{out}/horse_albedo_{nme}.png')
