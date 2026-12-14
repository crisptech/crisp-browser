# Build a labelled contact sheet of one engine's screenshots: python contact-sheet.py <engine>
import json, os, sys
from PIL import Image, ImageDraw
eng = sys.argv[1]
root = os.path.dirname(os.path.abspath(__file__))
final = json.load(open(os.path.join(root, 'results', f'compat-final-{eng}.json'), encoding='utf8'))
W, H, cols = 400, 250, 5
rows = (len(final['results']) + cols - 1) // cols
sheet = Image.new('RGB', (W * cols, (H + 22) * rows), 'white')
d = ImageDraw.Draw(sheet)
for i, r in enumerate(final['results']):
    x, y = (i % cols) * W, (i // cols) * (H + 22)
    p = os.path.join(root, 'results', 'screens', eng, r['id'] + '.png')
    if os.path.exists(p):
        im = Image.open(p).convert('RGB'); im.thumbnail((W - 4, H)); sheet.paste(im, (x + 2, y + 22))
    else:
        d.text((x + 10, y + 100), 'no screenshot', fill='red')
    d.rectangle([x, y, x + W - 1, y + 20], fill=(0, 120, 0) if r['pass'] else (180, 0, 0))
    d.text((x + 4, y + 4), f"{'PASS' if r['pass'] else 'FAIL'} {r['id']}", fill='white')
out = os.path.join(root, 'results', f'contact-{eng}.png')
sheet.save(out); print(out)
