"""plate.py OUT TITLE img=label ... : a labelled picture"""
import sys
from PIL import Image, ImageDraw, ImageFont
f = lambda s: ImageFont.truetype('/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf', s); A = [a.split('=') for a in sys.argv[3:]]; I = [Image.open(a).convert('RGB') for a, _ in A]; n = 3 if len(I) > 2 else 2; w, h = I[0].size; R = -(-len(I) // n); o = Image.new('RGB', (w * n, h * R + 56), '#1d1b18'); d = ImageDraw.Draw(o); d.text((16, 12), sys.argv[2], font=f(26), fill='#eee')
for i, im in enumerate(I): x, y = i % n * w, 56 + i // n * h; o.paste(im.resize((w, h)), (x, y)); d.text((x + 16, y + 12), A[i][1], font=f(24), fill='white', stroke_width=2, stroke_fill='black')
o.save(sys.argv[1])
