import requests,concurrent.futures as cf,io,zipfile,os,cv2,numpy as np
PH=dict(brick='red_brick_03',bone='marble_rock_01',bone2='marble_rock_02',core='broken_brick_wall',cobble='cobblestone_floor_07',stone='castle_wall_slates',slab='patterned_slate_tiles',wool='poly_wool_herringbone',timber='weathered_planks',darkwood='dark_wood',rust='rusty_metal_04',plaster='plastered_stone_wall',ground='brown_mud_03',rock='rock_face_03')
AC=dict(verd='Metal058C',bronze='Metal047B',iron='Metal046B')
os.makedirs('t',exist_ok=True)
def sv(n,k,b,gray):
    im=cv2.imdecode(np.frombuffer(b,np.uint8),cv2.IMREAD_COLOR)
    if gray: im=im[:,:,1]
    im=cv2.resize(im,(2048,2048),interpolation=cv2.INTER_AREA); cv2.imwrite(f't/{n}_{k}.png',im,[cv2.IMWRITE_PNG_COMPRESSION,1])
def ph(x):
    n,a=x
    try:
        j=requests.get(f'https://api.polyhaven.com/files/{a}',timeout=60).json(); inf=requests.get(f'https://api.polyhaven.com/info/{a}',timeout=60).json()
        for K,k in (('Diffuse','a'),('nor_gl','n'),('Rough','r'),('Displacement','h')):
            if K in j: sv(n,k,requests.get(j[K]['2k']['jpg']['url'],timeout=120).content,k in 'rh')
        return n,a,[v/1000 for v in inf.get('dimensions',[])][:2],[k for k in j]
    except Exception as e: return n,a,repr(e)[:200]
def ac(x):
    n,a=x
    try:
        z=zipfile.ZipFile(io.BytesIO(requests.get(f'https://ambientcg.com/get?file={a}_2K-JPG.zip',timeout=120).content))
        for f in z.namelist():
            for s,k in (('_Color','a'),('_NormalGL','n'),('_Roughness','r'),('_Displacement','h'),('_Metalness','m')):
                if s+'.jpg' in f: sv(n,k,z.read(f),k in 'rhm')
        return n,a,'ok'
    except Exception as e: return n,a,repr(e)[:200]
with cf.ThreadPoolExecutor(6) as e:
    for r in list(e.map(ph,PH.items()))+list(e.map(ac,AC.items())): print(r)
