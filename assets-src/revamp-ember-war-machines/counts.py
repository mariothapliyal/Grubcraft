import re,collections
def show(K,levels=(0,1,2,3),n=14):
    for l in levels:
        c=collections.Counter()
        for f in K.faces[l]: c[re.sub(r'[-\d.]+.*','',f[1])]+=len(f[4])
        print('lod',l,'parts',sum(c.values()),'crew',sum(len(r['F']) for r in K.raw[l]),c.most_common(n))
