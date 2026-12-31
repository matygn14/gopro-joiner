"""Genera el icono de GoProJoiner: logo GoPro + dos cintas de film pegandose.

Produce:
  - icon.png  (256x256, para la GUI)
  - icon.ico   (16/32/48/64, para Windows)
"""
from PIL import Image, ImageDraw


def film_strip(w, h, offset_x, color_body, color_hole, angle=0.0):
    """Dibuja una tira de cine con perforaciones. Devuelve una imagen RGBA."""
    img = Image.new("RGBA", (int(w), int(h)), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle([0, 0, w - 1, h - 1], radius=int(h * 0.18), fill=color_body)
    # Perforaciones (ojetes) arriba y abajo de la tira
    row_y_top = int(h * 0.22)
    row_y_bot = int(h * 0.78)
    hole_r = int(h * 0.09)
    gap = int(w / 7)
    x = gap
    while x < w - gap:
        for cy in (row_y_top, row_y_bot):
            d.ellipse(
                [x - hole_r, cy - hole_r, x + hole_r, cy + hole_r],
                fill=color_hole,
            )
        x += gap
    return img


def make_icon(size: int = 256) -> Image.Image:
    # Lienzo
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    RED = (230, 25, 35, 255)      # rojo GoPro
    RED_DARK = (160, 10, 18, 255)
    WHITE = (255, 255, 255, 255)
    FILM_A = (30, 30, 34, 255)    # cinta oscura
    FILM_B = (70, 70, 78, 255)    # cinta algo mas clara (se pega)
    HOLE = (245, 245, 245, 255)

    # ---- Cintas de film (dos, superpuestas, diagonal que se pegan) ----
    # Tira 1: diagonal superior, gira levemente hacia dentro (la que "sale")
    strip1 = film_strip(int(size * 0.62), int(size * 0.34), 0, FILM_A, HOLE)
    strip1 = strip1.rotate(18, resample=Image.BICUBIC, expand=True)
    p1 = (int(size * 0.06), int(size * 0.40))
    img.alpha_composite(strip1, p1)

    # Tira 2: diagonal inferior, girada en sentido opuesto, se superpone a la 1
    strip2 = film_strip(int(size * 0.62), int(size * 0.34), 0, FILM_B, HOLE)
    strip2 = strip2.rotate(-18, resample=Image.BICUBIC, expand=True)
    p2 = (int(size * 0.30), int(size * 0.50))
    img.alpha_composite(strip2, p2)

    # ---- Badge del logo GoPro en la interseccion (estrella/camara) ----
    cx = size // 2
    cy = int(size * 0.40)
    r = int(size * 0.17)
    # Sombra suave
    d.ellipse([cx - r - 3, cy - r - 3, cx + r + 3, cy + r + 3], fill=(0, 0, 0, 60))
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=RED, outline=RED_DARK, width=max(2, int(size * 0.012)))
    # "GP" blanco
    try:
        from PIL import ImageFont
        fnt = ImageFont.truetype("arial.ttf", int(r * 1.15))
        if fnt is None:
            fnt = ImageFont.load_default()
    except Exception:
        fnt = ImageFont.load_default()
    d.text((cx, cy - r // 2), "GP", font=fnt, fill=WHITE, anchor="mm")

    return img


def save_ico(img: Image.Image, path: str):
    sizes = [(16, 16), (32, 32), (48, 48), (64, 64)]
    img.save(path, sizes=sizes)


def main():
    base = "C:/Users/Matthew Gross/Desktop/Unidor GoPro"
    img = make_icon(256)
    img.save(f"{base}/icon.png")
    save_ico(img, f"{base}/icon.ico")
    print("OK ->", f"{base}/icon.png")
    print("OK ->", f"{base}/icon.ico")


if __name__ == "__main__":
    main()
