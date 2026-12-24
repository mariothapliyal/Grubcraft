"""Film contact poses. Merged into samurai.POSES on import.
Coordinates: metres, Y up, +Z forward (the way the character faces), +X = his left.
pelvis=(x,y,z); lean/pitch + = forward; twist about Y; feet L/R=(x,z,yaw,lift[,height]).
Sword modes: 'free' (chest frame sO/sD/sE), 'world' (absolute sO/sD/sE), 'sheath'."""
import samurai

FILM = {
 # overhead cut: blade high, about to come down, weight on the front (left) foot
 'cut': dict(pelvis=(0.0, 0.78, 0.14), lean=20, twist=6, roll=0, pyaw=0,
             feet=dict(L=(0.15, 0.62, 6, 0), R=(-0.17, -0.30, -20, 48)),
             head=(0, 10), left='tsuka_low', right='tsuka_hi', sword='free',
             sO=(0.0, 0.58, 0.20), sD=(0.0, 0.55, 0.75), sE=(0, 0, 1)),
 # parry: wide braced stance, blade raised across above the head, mune to the blow
 'parry': dict(pelvis=(0.0, 0.76, -0.16), lean=-4, twist=-12, roll=0, pyaw=0,
               feet=dict(L=(0.20, 0.22, 22, 0), R=(-0.20, -0.48, -30, 0)),
               head=(0, -4), left='tsuka_low', right='tsuka_hi', sword='free',
               sO=(-0.20, 0.66, 0.30), sD=(0.60, 0.72, 0.22), sE=(0, 0, -1)),
 'charge1': dict(pelvis=(0.0, 0.84, 0.15), lean=22, twist=-10, roll=0, pyaw=-4,
                 feet=dict(L=(0.12, 0.62, 6, 10), R=(-0.12, -0.52, -8, 60, 0.20)),
                 head=(0, 12), left='tsuka_low', right='tsuka_hi', sword='free',
                 sO=(-0.10, 0.20, 0.22), sD=(0.05, 0.30, 1.0), sE=(0, -1, 0.2)),
 'charge2': dict(pelvis=(0.0, 0.82, 0.12), lean=18, twist=12, roll=0, pyaw=6,
                 feet=dict(L=(0.12, -0.48, 8, 62, 0.22), R=(-0.12, 0.60, -6, 10)),
                 head=(-6, 8), left='tsuka_low', right='tsuka_hi', sword='free',
                 sO=(-0.22, 0.52, 0.06), sD=(0.10, 0.75, -0.60), sE=(0, 0, 1)),
 'stagger': dict(pelvis=(0.0, 0.84, -0.26), lean=-20, pitch=-16, twist=22, roll=8, pyaw=10,
                 feet=dict(L=(0.16, -0.46, 14, 0), R=(-0.16, 0.20, -8, 24)),
                 head=(10, -8), left=('swing', 0.45, 0.10, 0.28), right='tsuka_hi', sword='free',
                 sO=(-0.34, 0.12, 0.34), sD=(0.40, 0.25, 0.85), sE=(0, -1, 0)),
 'fall': dict(pelvis=(0.0, 0.62, -0.18), lean=0, pitch=-58, rroll=10, twist=10, roll=0, pyaw=0,
              feet=dict(L=(0.14, 0.15, 10, 50, 0.30), R=(-0.14, -0.30, -10, 14, 0.05)),
              head=(0, -12), left=('swing', 0.10, -0.55, 0.30), right=('swing', 0.20, -0.45, 0.30), sword='world',
              sO=(-0.55, 1.10, 0.10), sD=(-0.3, 0.9, 0.4), sE=(0, 0, 1)),
 'kneel': dict(pelvis=(0.0, 0.40, -0.28), lean=24, twist=-5, roll=0, pyaw=0,
               feet=dict(L=(0.14, 0.34, 8, 0), R=(-0.12, -0.50, -4, 80)),
               head=(0, 18), left='tsuka_low', right='tsuka_hi', sword='world',
               sO=(0.0, 0.84, 0.30), sD=(0.0, -1.0, 0.12), sE=(1, 0, 0)),
 # three bodies on the ground
 'body1': dict(pelvis=(0.0, 0.17, 0.0), lean=0, pitch=90, rroll=0, twist=14, roll=0, pyaw=0,   # face down
               feet=dict(L=(0.15, -0.95, 8, -70, 0.10), R=(-0.12, -0.80, -14, -70, 0.10)),
               head=(35, 0), left=('swing', 0.50, -0.30, 0.22), right=('swing', 0.30, 0.10, 0.20), sword='sheath'),
 'body2': dict(pelvis=(0.0, 0.20, 0.0), lean=0, pitch=-90, rroll=0, twist=-8, roll=0, pyaw=0,  # on the back
               feet=dict(L=(0.20, -0.85, 22, 0, 0.06), R=(-0.12, -0.95, -10, 0, 0.08)),
               head=(-10, -6), left=('swing', 0.25, -0.55, 0.45), right=('swing', 0.10, 0.20, 0.25), sword='world',
               sO=(-0.55, 0.05, 0.40), sD=(0.2, 0.0, 1.0), sE=(0, 1, 0)),
 'body3': dict(pelvis=(0.0, 0.24, 0.0), lean=14, pitch=0, rroll=90, twist=0, roll=0, pyaw=0,   # on his side, knees drawn up
               feet=dict(L=(0.16, 0.38, 6, 0, 0.12), R=(-0.10, 0.50, -20, 0, 0.30)),
               head=(0, 10), left=('swing', 0.30, 0.30, 0.20), right=('swing', 0.40, 0.25, 0.20), sword='sheath'),
}
import os
HP = float(os.environ.get('HP', '16'))
HY = float(os.environ.get('HY', '-19'))
FILM['hero_cut'] = dict(FILM['cut'], pelvis=(0.0, 0.76, 0.12), lean=22, twist=10, head=(HY, HP),
                        sO=(-0.28, 1.04, 0.14), sD=(0.45, 0.60, -0.65), sE=(-0.42, 0.21, 0.35), epole=(1.0, 0.8, -0.1))
FILM['hero_parry'] = dict(FILM['parry'])
samurai.POSES.update(FILM)
