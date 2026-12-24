"""Real human bones from BodyParts3D, (c) The Database Center for Life Science, licensed under
CC Attribution 4.0 International. Writes bones.npz: '<name>|V' (metres, Y up, facing +Z, character's left = +X)
and '<name>|F' for every bone.   usage: python -I fetch_bones.py EXTRACTED_OBJ_DIR OUT.npz
Source zip: https://dbarchive.biosciencedbc.jp/data/bodyparts3d/LATEST/partof_BP3D_4.0_obj_99.zip"""
import sys, glob, re, os
import numpy as np
ORD = 'First Second Third Fourth Fifth Sixth Seventh Eighth Ninth Tenth Eleventh Twelfth'.split()
SIDE = r'(Left|Right) '
PAT = [r'(%s) (cervical|thoracic|lumbar) vertebra$' % '|'.join(ORD), r'(Atlas|Axis|Sacrum|Mandible|Hyoid bone|Body of sternum|Manubrium.*|Xiphoid.*|Coccyx|Vomer|Ethmoid.*)$',
       r'(Frontal|Occipital|Sphenoid) bone$', SIDE + r'(parietal|temporal|zygomatic|nasal|lacrimal|palatine|hip) bone$',
       SIDE + r'(maxilla|femur|tibia|fibula|patella|humerus|radius|ulna|scapula|clavicle|talus|calcaneus)$', SIDE + r'\w+ (rib|metacarpal bone|metatarsal bone)$',
       SIDE + r'.*(cuneiform|cuboid|navicular) bone$', r'Navicular bone of', r'(Proximal|Middle|Distal) phalanx of',
       SIDE + r'(scaphoid|lunate|triquetr\w+|pisiform|trapez\w+|capitate|hamate).*$', r'.*(incisor|canine|molar|premolar|tooth).*', SIDE + r'\w+ costal cartilage$', r'Intervertebral disk of (.*lumbar|tenth|eleventh|twelfth).*']
out, info = {}, []
for p in sorted(glob.glob(sys.argv[1] + '/**/*.obj', recursive=True)):
    t = open(p, errors='ignore').read()
    n = re.search(r'English name : (.*)', t)
    if not n: continue
    n = n.group(1).strip()
    if not any(re.match(q, n) for q in PAT) or 'cusp' in n.lower(): continue
    V = np.array([l.split()[1:4] for l in t.splitlines() if l.startswith('v ')], float)
    F = np.array([[int(k.split('/')[0]) - 1 for k in l.split()[1:4]] for l in t.splitlines() if l.startswith('f ')])
    V = np.stack([V[:, 0], V[:, 2], -V[:, 1]], 1) / 1000
    key = n; k = 2
    while key + '|V' in out: key = f'{n} #{k}'; k += 1
    out[key + '|V'] = V.astype('f4'); out[key + '|F'] = F.astype('i4'); info.append((key, len(F), V.mean(0).round(3).tolist()))
np.savez_compressed(sys.argv[2], **out)
for i in info: print(*i)
