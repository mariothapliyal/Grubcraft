"""python reexport.py NAME OUT: rewrite the detail levels from the last bake's saved state"""
import sys, os
n = sys.argv[1]; g = f'/mnt/project-files/assets-src/grubcraft/ember/{n}/{n}.glb'
import rv; rv.reset(); u = rv.Unit(n, g).load(); u.export(sys.argv[2], (8000, 2000, 400))
