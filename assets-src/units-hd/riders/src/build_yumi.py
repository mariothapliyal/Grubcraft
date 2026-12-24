"""build_yumi.py OUT [--size N] [--fast]: runs the shared kit's build.py on unit_yumi with the bowman's 63-joint rig"""
import os, sys, runpy
here = os.path.dirname(os.path.abspath(__file__)); K = '/tmp/w/assets-src/units-hd/src'; sys.path[:0] = [here, K]
os.environ['GAME_SKEL'] = '/mnt/project-files/assets-src/grubcraft/ember/yumi-ashigaru/yumi-ashigaru.glb'; os.environ.setdefault('UNIT_CACHE', '/tmp/unitcache_yumi')
sys.argv = [K + '/build.py', 'unit_yumi', 'A'] + sys.argv[1:]; runpy.run_path(K + '/build.py', run_name='__main__')
import subprocess; subprocess.check_call([sys.executable, here + '/fixclips.py', next(a for a in sys.argv[3:] if a[0] != '-') + '/yumi-ashigaru_lod0.glb', 'cheer:Wave:Idle_Bow'])
subprocess.check_call([sys.executable, here + '/ground.py', next(a for a in sys.argv[3:] if a[0] != '-'), 'Walk_Bow', 'Run_Bow'])
