"""Download the MakeHuman (CC0 1.0) data this build needs from raw.githubusercontent.com.
usage: python fetch_makehuman.py [DEST]  (default /tmp/mhd); then export MH_DIR=DEST"""
import sys, os, urllib.request
dest = sys.argv[1] if len(sys.argv) > 1 else '/tmp/mhd'
B = 'https://raw.githubusercontent.com/makehumancommunity/makehuman/master/makehuman/data/'
files = ['3dobjs/base.obj', 'rigs/default.mhskel', 'rigs/default_weights.mhw', 'targets/macrodetails/asian-male-young.target', 'targets/macrodetails/asian-male-old.target']
for a in ('young', 'old'):
    for m in ('minmuscle', 'averagemuscle', 'maxmuscle'):
        for w in ('minweight', 'averageweight', 'maxweight'):
            files.append(f'targets/macrodetails/universal-male-{a}-{m}-{w}.target')
files += ['targets/nose/nose-width-incr.target', 'targets/chin/chin-height-incr.target', 'targets/nose/nose-width-decr.target', 'targets/chin/chin-prominent-incr.target', 'targets/head/head-fat-incr.target', 'targets/head/head-oval.target', 'targets/head/head-rectangular.target', 'targets/head/head-square.target', 'targets/chin/chin-bones-incr.target', 'targets/nose/nose-hump-incr.target', 'targets/cheek/l-cheek-volume-decr.target', 'targets/cheek/r-cheek-volume-decr.target', 'targets/forehead/forehead-scale-vert-incr.target', 'targets/chin/chin-width-decr.target', 'targets/nose/nose-scale-vert-decr.target', 'targets/nose/nose-point-up.target', 'targets/cheek/l-cheek-bones-incr.target', 'targets/cheek/r-cheek-bones-incr.target', 'targets/nose/nose-scale-horiz-incr.target', 'targets/nose/nose-flaring-incr.target', 'targets/cheek/l-cheek-volume-incr.target', 'targets/cheek/r-cheek-volume-incr.target']
for f in files:
    p = os.path.join(dest, f); os.makedirs(os.path.dirname(p), exist_ok=True)
    if not os.path.exists(p):
        try: urllib.request.urlretrieve(B + f, p)
        except Exception as e: print('skip', f, e)
print('ok', dest)
