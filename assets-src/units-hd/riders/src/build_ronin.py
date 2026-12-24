"""build_ronin.py blades|bows OUT [--size N] [--fast]: runs the shared kit's build.py on the hired ronin, on the rigs of the units they borrow today"""
import os, sys, runpy, subprocess
here = os.path.dirname(os.path.abspath(__file__)); K = '/tmp/w/assets-src/units-hd/src'; sys.path[:0] = [here, K]; k = sys.argv[1]; out = sys.argv[2]
if k == 'bows': os.environ['GAME_SKEL'] = '/mnt/project-files/assets-src/grubcraft/ember/yumi-ashigaru/yumi-ashigaru.glb'
os.environ.setdefault('UNIT_CACHE', '/tmp/unitcache_ronin_' + k)
sys.argv = [K + '/build.py', 'unit_ronin_' + k, 'A'] + sys.argv[2:]; runpy.run_path(K + '/build.py', run_name='__main__')
if k == 'bows':
    subprocess.check_call([sys.executable, here + '/fixclips.py', out + '/ronin-bows_lod0.glb', 'cheer:Wave:Idle_Bow']); subprocess.check_call([sys.executable, here + '/ground.py', out, 'Walk_Bow', 'Run_Bow'])
