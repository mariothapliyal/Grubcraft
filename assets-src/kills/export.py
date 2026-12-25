"""python export.py OUT [part ...]: the kills as mesh-less glTFs on each model's own rig, and each half's line for models.ron."""
import sys,os,json,riders,heroes,foes
from foes import *
OUT=sys.argv[1]; P=sys.argv[2:] ; os.makedirs(OUT+'/lines',exist_ok=True); os.makedirs(OUT+'/foes',exist_ok=True); os.makedirs(OUT+'/ember-men',exist_ok=True)
SLUG=dict(usurer='the-usurer',undertaker='the-undertaker',refractor='the-refractor',magnate='the-magnate',maestro='the-maestro',onmyoji='onmyoji',bell='the-hollow-bell',queen='queen',devourer='devourer',whisperer='whisperer')
def put(part,rig,path,kills,half,weapon=None):
    clips={}; L=[]
    for x in kills:
        a=f'K_{x.name}_Kill'+('' if half=='k' else 'ed'); clips[a]=x.kp if half=='k' else x.vp
        l=f'(anim: "{a}", act: "{"Kill" if half=="k" else "Killed"}"'
        if half=='k' and weapon: l+=f', weapon: "{weapon[x.name]}"'
        l+=f', contact: Some({round(x.c/30,3)}), pair: Some("{x.name}")'
        if half=='k':
            l+=f', reach: Some({x.reach})'
            if x.size!=1: l+=f', victim_size: Some({round(x.size,4)})'
        L.append(l+')')
    write(rig,OUT+'/'+path,clips); json.dump({path:L},open(f'{OUT}/lines/{path.replace("/","_")}.json','w'),indent=1); print(path,len(clips),flush=True)
riders.man=Man(fixed=False)
def cav(): R=RD(); ms=R['mounted-samurai']; return R,ms
def strip(xs): # one file per part of the men's halves; joined after
    import pickle
    for x in xs: pickle.dump((x.name,x.n,x.c,x.vp),open(f'{OUT}/lines/v_{x.name}.pkl','wb'))
for p in P:
    if p in RD():
        R,ms=cav(); k=R[p]; h=horsemen()['mounted-samurai']; xs=[riders.trample(k,ms)]
        if p=='mounted-samurai': xs.append(riders.sidecut(k)); strip(xs)
        if p=='yabusame': y=riders.shot(k); strip([y]); xs.append(y)
        if p in('glass-striders','debt-collectors'): y=riders.gaff(k); strip([y]); xs.append(y)
        put(p,k,f'foes/{p}-kills-2.glb',xs+[foes.killers()[p](h)],'k')
        hm=horsemen()[p]; vs=[]
        for kind,(C,N) in CN.items():
            nm='Joust' if kind=='Joust' else 'Unhorse_'+kind; z=Kill(nm,hm.r,hm.r,N,C,1,K=lambda f: hm.r.idle,V=lambda f: death(hm,f,C,N,kind)).fill(); vs.append(z)
        put(p,hm.r,f'foes/{p}-deaths-1.glb',vs,'v')
    elif p=='foot':
        h=horsemen()['mounted-samurai']; K=foes.killers(); a,b=K['kat'](h),K['yari'](h); put(p,a.k,'ember-men/ember-men-unhorse-1.glb',[a,b],'k',{'Unhorse_Cut':'TwoHanded','Unhorse_Thrust':'Spear'})
        for s,n,w in (('pike','bone-pikes','Polearm'),('mil','grubfolk-militia',None)): x=K[s](h); put(p,x.k,f'foes/{n}-unhorse-1.glb',[x],'k',w and {'Unhorse_Thrust':w})
    elif p=='join':
        import glob,pickle; m=riders.man; xs=[]
        for f in sorted(glob.glob(OUT+'/lines/v_*.pkl')):
            n,N,c,vp=pickle.load(open(f,'rb')); z=Kill(n,m,m,N,c,1); z.vp=vp; xs.append(z)
        put(p,m,'ember-men/ember-men-victims-6.glb',xs,'v')
    else: x=heroes.ALL[p](); strip([x]); put(p,x.k,f'foes/{SLUG[p]}-kills.glb',[x],'k')
