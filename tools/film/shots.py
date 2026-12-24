"""Cameras, in the valley's own metres: (x, height above ground, z)."""
SHOTS = {
    # above the shoulder of the clash: indigo to the left, red to the right, the seam between them leading to the burning hamlet
    'wide': dict(cam=(63, 5.4, 47), look=(-20, 8.2, 32), fov=60, embers=160, embernear=7., rain=0, sun=44., part=4.2, keep=(-736.1, 85.3, 2., 2.2), mist=.0125, misttop=5., glow=(.40, .8), haze=.00055, ev=1.05, skyview=.42, sky=.9, sunpos=(-.72, .34, -.60), pools=[(26, 41, 24, 8, .12), (-32, 26, 15, 10, .3)], h=960, burn=1,  fine=(-26, 74, 22, 60), cell=.06, focus=30, fstop=8, grass=.8, gap=3, flags=5.),
    # low in the mud, along the line where they meet
    'clash': dict(cam=(27.95, .72, 44.95), look=(9.3, 2.15, 37.5), fov=50, mist=.010, sky=.62, sun=30., skyview=.40, embers=350, rain=2200, rims=[(20.4, 41.0, 3.4, 420., .5)], rimto=(23.4, 43.3), gap=3.4, duels=[(23.4, 43.3, -1, .12)], arc=dict(about=(23.4, 43.3), angle=(25, 7), radius=(4.95, 4.2), high=(.55, 1.05), aim=(2.3, 1.9), lead=1.7), room=[(23.4, 43.3, 2.3), (25.4, 43.9, 2.), (27.8, 45.3, 1.9), (27.5, 43.9, 1.7), (25.2, 46.6, 2.2)], burn=1, ev=1.3, fine=(-14, 34, 28, 54), cell=.03, focus=4.7, fstop=2.8, grass=1., prints=9),
    # the red hero's front left, the last sun over his far shoulder; the man he is about to cut down at the left edge
    'hero': dict(cam=(13.9, 1.12, 46.6), look=(12.05, 1.32, 43.6), fov=37, h=960, fine=(-6, 22, 30, 52), cell=.025, focus=3.6, fstop=2., grass=1., prints=9, gap=3., mist=.009, sky=.55, sun=30., burn=1, ev=1.38, skyview=.30, pools=[(11, 43.5, 3.2, 2.4, 0), (4, 30, 5, 4, 0), (22, 36, 4, 3, .3)], shade=.10, embers=260, rain=1800, rims=[(10.6, 41.6, 3.2, 260., .4)], rimto=(12, 43.4),
                 room=[(12, 43.6, 1.9), (13., 45.2, 1.4)], duels=[(11.95, 43.9, -1, -.15)]),
}
SUN = (-.80, .15, -.62)   # towards the sun: low, behind the red army
