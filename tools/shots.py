"""Fausses captures d'écran d'un ERP générique (formulaires), avec les zones des champs."""
import base64, io
from PIL import Image, ImageDraw, ImageFont
F = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
FB = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
def font(s, b=False): return ImageFont.truetype(FB if b else F, s)

def screen(title, fields, grid=None, buttons=("F2 Rechercher", "F10 Valider", "Échap Quitter"), W=1000):
    """fields: liste de (libellé, valeur, largeur_px, colonne 0/1, obligatoire). Retourne (dataurl, {libellé: zone})."""
    rows = [sum(1 for f in fields if f[3] == c) for c in (0, 1)]
    H = 120 + max(rows) * 44 + (40 + 26 * (len(grid[1]) + 1) if grid else 0) + 70
    im = Image.new("RGB", (W, H), "#e9edf2"); d = ImageDraw.Draw(im)
    d.rectangle([0, 0, W, 34], fill="#2f4f7f"); d.text((14, 8), "SilverCS  —  " + title, font=font(15, True), fill="white")
    d.rectangle([0, 34, W, 66], fill="#d5dde8")
    x = 12
    for b in buttons:
        tw = d.textlength(b, font=font(12)) + 20
        d.rounded_rectangle([x, 40, x + tw, 60], 4, fill="#f7f9fb", outline="#9aa8b8"); d.text((x + 10, 43), b, font=font(12), fill="#1d2b3a"); x += tw + 8
    zones = {}; y0 = 86; cnt = [0, 0]
    for lab, val, w, col, mand in fields:
        cx = 20 + col * (W // 2); y = y0 + cnt[col] * 44; cnt[col] += 1
        d.text((cx, y + 6), lab + (" *" if mand else ""), font=font(13), fill="#b42318" if mand else "#1d2b3a")
        ix = cx + 170
        d.rectangle([ix, y, ix + w, y + 28], fill="white", outline="#8a99ab")
        d.text((ix + 6, y + 6), val, font=font(13), fill="#111")
        zones[lab] = {"x": round((ix - 3) / W, 4), "y": round((y - 3) / H, 4), "w": round((w + 6) / W, 4), "h": round(34 / H, 4)}
    if grid:
        heads, lines = grid[0], grid[1]; gy = y0 + max(rows) * 44 + 16; gw = W - 40
        cw = gw / len(heads)
        d.rectangle([20, gy, 20 + gw, gy + 26], fill="#c7d2e0")
        for i, hd in enumerate(heads): d.text((26 + i * cw, gy + 6), hd, font=font(12, True), fill="#1d2b3a")
        for r, ln in enumerate(lines):
            yy = gy + 26 * (r + 1)
            d.rectangle([20, yy, 20 + gw, yy + 26], fill="white" if r % 2 == 0 else "#f4f6f9", outline="#dde3ea")
            for i, v in enumerate(ln): d.text((26 + i * cw, yy + 6), v, font=font(12), fill="#111")
        zones["__grid__"] = {"x": round(18 / W, 4), "y": round((gy - 2) / H, 4), "w": round((gw + 4) / W, 4), "h": round((26 * (len(lines) + 1) + 4) / H, 4)}
    d.rectangle([0, H - 26, W, H], fill="#d5dde8"); d.text((12, H - 21), "Société 01  |  Utilisateur DEMO  |  Exercice 2026", font=font(11), fill="#44546a")
    buf = io.BytesIO(); im.save(buf, "PNG", optimize=True)
    return "data:image/png;base64," + base64.b64encode(buf.getvalue()).decode(), zones
