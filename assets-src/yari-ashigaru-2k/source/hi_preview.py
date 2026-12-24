import bpy, sys, os, math
from mathutils import Vector
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); sys.dont_write_bytecode = True
import stage as st
a = sys.argv[sys.argv.index('--') + 1:]
blend, out, tx, ty, tz, dist, az, el, lens, w, h, samples = a[0], a[1], *map(float, a[2:6]), float(a[6]), float(a[7]), float(a[8]), int(a[9]), int(a[10]), int(a[11])
bpy.ops.wm.open_mainfile(filepath=blend)
arm = bpy.data.objects['Ashigaru_Rig']
arm.data.pose_position = 'REST'
pass


bpy.context.scene.frame_set(10)
st.stage(target=(tx, ty, tz), dist=dist, az=az, el=el, lens=lens, res=(w, h), samples=samples)
st.render(out)
