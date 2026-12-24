"""prof.py script [look]: triangles by part, for keeping to budget"""
import sys,importlib,collections; sys.argv=[sys.argv[0]]+sys.argv[1:]
import kit
m=importlib.import_module(sys.argv[1]); look=sys.argv[2] if len(sys.argv)>2 else 'final'
T=[]
for l in range(4):
    c=collections.Counter(); o=kit.Look.add
    def add(s,ch,P,*a,**k):
        n=len(__import__('numpy').asarray(P,float).reshape(-1,3,3)); f=sys._getframe(1); names=[]
        while f:
            if f.f_code.co_filename.endswith(('parts.py','parts2.py',sys.argv[1]+'.py')): names.append(f.f_code.co_name)
            f=f.f_back
        c[names[0] if len(names)<2 or names[0]!='wall' else 'wall']+=n; return o(s,ch,P,*a,**k)
    kit.Look.add=add; L=kit.Look(kit.Atlas(),look,l,kit.Cells(m.SEEDS) if look=='pieces' else None); m.draw(L); kit.Look.add=o; T.append(c)
for k in sorted(T[0]|T[1],key=lambda k:-T[0][k]): print('%-14s'%k,*['%6d'%t[k] for t in T])
print('TOTAL         ',*['%6d'%sum(t.values()) for t in T])
