"""label.py IN OUT : mark a picture as a Blender render"""
import sys; from PIL import Image, ImageDraw; a = Image.open(sys.argv[1]); ImageDraw.Draw(a).text((12, 8), 'Blender render, not the game', fill=(20, 20, 20), font_size=24); a.save(sys.argv[2])
