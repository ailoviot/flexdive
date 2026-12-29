"""Dibuja el logo de flexDive (una mantarraya plegada como un cursor, en el mar de noche) en assets/flexdive.png, .ico y .svg."""
import math
import os
from PIL import Image, ImageDraw, ImageFilter

DESTINO = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates", "app", "assets")
# Todo en un lienzo de 64. Degradados: (de dónde, a dónde, paradas).
MAR = ((10, 0), (48, 64), [(0, "#1b8791"), (.45, "#0b3d63"), (1, "#0a1440")])
# La luz que entra desde arriba: centro, alcance y paradas (con cuánta opacidad).
SOL, ALCANCE, LUZ, FUERZA = (14, 6), 46, [(0, "#b9fff0", .95), (.45, "#4df0dc", .35), (1, "#4df0dc", 0)], .5
# Media manta mirando arriba, con el centro en 0, por curvas (control, control, fin): morro, ala y cola. La otra es su espejo.
ALA = [(0, -27), ((3.6, -27), (6.2, -25.4), (8.8, -22.8)), ((17.2, -14.6), (28.7, -2.5), (33, 15)), ((25.1, 8), (15.2, 4.5), (7.3, 10)),
       ((3.6, 13.5), (1.8, 20.5), (0, 33))]
ALA_CLARA = ((4, -20), (-26, 16), [(0, "#ffffff"), (1, "#8af5e2")])
ALA_HONDA = ((0, -16), (28, 16), [(0, "#7ff0de"), (1, "#1580c8")])
BORDE, GIRO, ESCALA, SITIO = 1.2, -42, .76, (31, 30.5)
SOMBRA, OPACA, CAE, DIFUSA = "#020b1c", .5, (2.2, 3.8), 2.2
CANTO, GROSOR_CANTO = .22, 1.2


def cuadro():
    """Un cuadro de esquinas continuas (superelipse)."""
    f = lambda v: 32 + 31 * math.copysign(abs(v) ** .4, v)
    return [(f(math.cos(2 * math.pi * k / 360)), f(math.sin(2 * math.pi * k / 360))) for k in range(360)]


def espejo(camino):
    e = lambda p: (-p[0], p[1])
    return [e(camino[0])] + [tuple(e(p) for p in s) for s in camino[1:]]


def puntos(camino):
    salida = [camino[0]]
    for b, c, d in camino[1:]:
        a = salida[-1]
        for i in range(1, 97):
            t = i / 96
            u = 1 - t
            salida.append(tuple(u ** 3 * a[k] + 3 * u * u * t * b[k] + 3 * u * t * t * c[k] + t ** 3 * d[k] for k in (0, 1)))
    # El lado recto del pliegue también lleva borde.
    x, y = salida[-1]
    return salida + [(x + (camino[0][0] - x) * i / 96, y + (camino[0][1] - y) * i / 96) for i in range(1, 97)]


def colocar(p, mueve=(0, 0)):
    a = math.radians(GIRO)
    return (SITIO[0] + mueve[0] + ESCALA * (p[0] * math.cos(a) - p[1] * math.sin(a)), SITIO[1] + mueve[1] + ESCALA * (p[0] * math.sin(a) + p[1] * math.cos(a)))


def tono(t, paradas):
    rgb = lambda c: [int(c[i:i + 2], 16) for i in (1, 3, 5)]
    t = min(max(t, 0), 1)
    for p, q in zip(paradas, paradas[1:]):
        if t <= q[0]:
            u = (t - p[0]) / (q[0] - p[0])
            return tuple(x + (y - x) * u for x, y in zip(rgb(p[1]) + list(p[2:]), rgb(q[1]) + list(q[2:])))


def pintar(s, color, modo="RGB"):
    """Un color por punto del lienzo. Se pinta chico (es suave) y se amplía."""
    chico = Image.new(modo, (256, 256))
    chico.putdata([color((x + .5) / 4, (y + .5) / 4) for y in range(256) for x in range(256)])
    return chico.resize((s, s), Image.BICUBIC)


def lineal(s, degradado, lugar=lambda p: p):
    a, b, paradas = degradado
    (ax, ay), (bx, by) = lugar(a), lugar(b)
    vx, vy = bx - ax, by - ay
    return pintar(s, lambda x, y: tuple(map(round, tono(((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy), paradas))))


def dibujar(lado):
    s = max(1024, lado * 4)
    k = s / 64

    def relleno(pts, borde=0):
        m = Image.new("L", (s, s), 0)
        d = ImageDraw.Draw(m)
        pts, r = [(x * k, y * k) for x, y in pts], borde * k / 2
        d.polygon(pts, fill=255)
        if r:
            for x, y in pts:
                d.ellipse((x - r, y - r, x + r, y + r), fill=255)
        return m

    img = lineal(s, MAR)
    distancia = lambda x, y: math.hypot(x - SOL[0], y - SOL[1]) / ALCANCE
    img.paste(pintar(s, lambda x, y: tuple(map(round, tono(distancia(x, y), LUZ)[:3]))),
              mask=pintar(s, lambda x, y: round(255 * FUERZA * tono(distancia(x, y), LUZ)[3]), "L"))
    alas = [(espejo(ALA), ALA_CLARA), (ALA, ALA_HONDA)]
    sombra = Image.new("L", (s, s), 0)
    for ala, _ in alas:
        sombra.paste(255, mask=relleno([colocar(p, CAE) for p in puntos(ala)], BORDE * ESCALA))
    sombra = sombra.filter(ImageFilter.GaussianBlur(DIFUSA * ESCALA * k)).point(lambda v: round(v * OPACA))
    img.paste(Image.new("RGB", (s, s), SOMBRA), mask=sombra)
    for ala, degradado in alas:
        img.paste(lineal(s, degradado, colocar), mask=relleno([colocar(p) for p in puntos(ala)], BORDE * ESCALA))
    # El canto de luz: la franja interior del borde.
    pts = [(x * k, y * k) for x, y in cuadro()]
    canto = Image.new("L", (s, s), 0)
    ImageDraw.Draw(canto).line(pts + pts[:2], fill=round(255 * CANTO), width=round(GROSOR_CANTO * k), joint="curve")
    img.paste(Image.new("RGB", (s, s), "#ffffff"), mask=canto)
    img.putalpha(relleno(cuadro()))
    return img.resize((lado, lado), Image.LANCZOS)


def svg():
    n = lambda p: f"{round(p[0], 2):g} {round(p[1], 2):g}"
    d = f"M{n(ALA[0])}" + "".join("C" + " ".join(n(p) for p in s) for s in ALA[1:]) + "Z"
    e = f"M{n(espejo(ALA)[0])}" + "".join("C" + " ".join(n(p) for p in s) for s in espejo(ALA)[1:]) + "Z"
    marco = "M" + "L".join(n(p) for p in cuadro()[::2]) + "Z"

    def grad(nombre, g):
        (x1, y1), (x2, y2), paradas = g
        return (f'<linearGradient id="{nombre}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" gradientUnits="userSpaceOnUse">'
                + "".join(f'<stop offset="{o}" stop-color="{c}"/>' for o, c in paradas) + "</linearGradient>")

    sol = "".join(f'<stop offset="{o}" stop-color="{c}" stop-opacity="{a}"/>' for o, c, a in LUZ)
    ala = lambda camino, c: f'<path d="{camino}" fill="{c}" stroke="{c}"/>'
    sitio = lambda x, y: f'transform="translate({x:g} {y:g}) rotate({GIRO}) scale({ESCALA})" stroke-width="{BORDE}" stroke-linejoin="round"'
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><title>flexDive</title><defs>{grad("mar", MAR)}{grad("clara", ALA_CLARA)}{grad("honda", ALA_HONDA)}'
            f'<radialGradient id="sol" cx="{SOL[0]}" cy="{SOL[1]}" r="{ALCANCE}" gradientUnits="userSpaceOnUse">{sol}</radialGradient>'
            f'<clipPath id="marco"><path d="{marco}"/></clipPath>'
            f'<filter id="difusa" x="-.5" y="-.5" width="2" height="2"><feGaussianBlur stdDeviation="{DIFUSA}"/></filter></defs>'
            f'<g clip-path="url(#marco)"><path d="M0 0H64V64H0Z" fill="url(#mar)"/><path d="M0 0H64V64H0Z" fill="url(#sol)" opacity="{FUERZA}"/>'
            f'<g {sitio(SITIO[0] + CAE[0], SITIO[1] + CAE[1])} filter="url(#difusa)" opacity="{OPACA}">{ala(e, SOMBRA)}{ala(d, SOMBRA)}</g>'
            f'<g {sitio(*SITIO)}>{ala(e, "url(#clara)")}{ala(d, "url(#honda)")}</g>'
            f'<path d="{marco}" fill="none" stroke="#fff" stroke-opacity="{CANTO}" stroke-width="{GROSOR_CANTO}"/></g></svg>\n')


if __name__ == "__main__":
    tamanos = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    grande = dibujar(1024)
    imagenes = [grande.resize((t, t), Image.LANCZOS) for t in tamanos]
    imagenes[-1].save(os.path.join(DESTINO, "flexdive.png"), optimize=True)
    imagenes[-1].save(os.path.join(DESTINO, "flexdive.ico"), sizes=[(t, t) for t in tamanos], append_images=imagenes[:-1])
    # En Mac, con el margen de los iconos de Apple.
    mac = Image.new("RGBA", (1024, 1024))
    mac.paste(grande.resize((836, 836), Image.LANCZOS), (94, 94))
    mac.save(os.path.join(DESTINO, "..", "..", "..", "instalador", "mac", "icono.png"), optimize=True)
    with open(os.path.join(DESTINO, "flexdive.svg"), "w", encoding="utf-8", newline="\n") as f:
        f.write(svg())
