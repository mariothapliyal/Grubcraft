import json,os,sys,urllib.request,concurrent.futures as cf,zipfile,io
H={'User-Agent':'assets-fetch/1.0'}
def get(u): return urllib.request.urlopen(urllib.request.Request(u,headers=H),timeout=180).read()
def acg(a):
    d='acg/'+a
    if os.path.isdir(d):return
    z=zipfile.ZipFile(io.BytesIO(get(f'https://ambientcg.com/get?file={a}_{"2K" if a[:4] in("Leaf","Foli","Flow") else "2K"}-PNG.zip' if a[:4] in("Leaf","Foli","Flow") else f'https://ambientcg.com/get?file={a}_2K-JPG.zip')))
    os.makedirs(d)
    for n in z.namelist():
        b=os.path.basename(n)
        if b and any(k in b for k in('Color','NormalGL','Rough','Opacity','AmbientOcc','Displ')): open(d+'/'+b,'wb').write(z.read(n))
def ph(a,res='2k'):
    j=json.load(open(f'phf/{a}.json'))['gltf'][res]['gltf'];d='ph/'+a;os.makedirs(d+'/textures',exist_ok=True)
    fs=[(a+'.gltf',j['url'])]+[(k,v['url']) for k,v in j['include'].items()]
    for k,u in fs:
        assert '..' not in k
        p=d+'/'+k
        if not os.path.exists(p): open(p,'wb').write(get(u))
A='LeafSet016 LeafSet030 LeafSet012 LeafSet019 LeafSet024 LeafSet013 LeafSet007 LeafSet014 LeafSet002 LeafSet015 Foliage001 Foliage002 Foliage003 Foliage004 Foliage005 Foliage006 FlowerSet001 Bark001 Bark014 Bark012 Bark007 Bark010 Bark013 Bark015 Bark006 Moss002 Rock035 Snow010A'.split()
P='boulder_01 rock_moss_set_01 rock_moss_set_02 namaqualand_boulder_02 namaqualand_boulder_03 namaqualand_boulder_04 namaqualand_boulder_05 namaqualand_boulder_06 namaqualand_boulders_01 namaqualand_cliff_01 namaqualand_stones_01 namaqualand_rocks_01 moon_rock_01 rock_face_01 rock_face_02 stone_01 tree_stump_01 tree_stump_02 dead_tree_trunk dead_tree_trunk_02 fern_02 dandelion_01 dry_branches_medium_01 shrub_03 shrub_04 weed_plant_02 periwinkle_plant wild_rooibos_bush'.split()
def run(f,a):
    try:f(a);return a+' ok'
    except Exception as e:return f'{a} FAIL {e}'
with cf.ThreadPoolExecutor(8) as ex:
    r=[ex.submit(run,acg,a) for a in A]+[ex.submit(run,ph,a) for a in P]
    print([x.result() for x in r if 'FAIL' in x.result()])
