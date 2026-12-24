"""Caravan_Die: the old clip lifts the horse 0.4 m as it rolls over, leaving it lying in mid air. Mirror that rise into a fall on to its side."""
import struct, json
import numpy as np
def patch(path, clip='Caravan_Die', node='H_Pelvis', rest=1.2, down=.31):
    d = bytearray(open(path, 'rb').read()); n = struct.unpack_from('<I', d, 12)[0]; j = json.loads(d[20:20 + n]); base = 28 + n
    a = next(a for a in j['animations'] if a['name'] == clip); c = next(c for c in a['channels'] if c['target']['path'] == 'translation' and j['nodes'][c['target']['node']]['name'] == node); k = j['accessors'][a['samplers'][c['sampler']]['output']]; v = j['bufferViews'][k['bufferView']]
    o = base + v.get('byteOffset', 0) + k.get('byteOffset', 0); p = np.frombuffer(bytes(d[o:o + 12 * k['count']]), '<f4').reshape(-1, 3).copy(); e = np.clip((p[:, 1] - rest) / (p[-1, 1] - rest), 0, 1); p[:, 1] = rest + (down - rest) * e ** 1.5; d[o:o + 12 * k['count']] = p.astype('<f4').tobytes()
    if 'min' in k:
        lo, hi = p.min(0).tolist(), p.max(0).tolist(); k['min'], k['max'] = lo, hi; js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4); d = d[:20] + js + d[20 + n:]; struct.pack_into('<I', d, 12, len(js)); struct.pack_into('<I', d, 8, len(d))
    open(path, 'wb').write(d)
