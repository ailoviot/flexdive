"""Dibuja docs/arquitectura.es.svg y docs/arquitectura.en.svg: las piezas de flexDive y por dónde pasa una orden.
Cada dibujo va entero en su idioma: las carpetas del código tienen nombre en español y se explican en el README, no aquí."""
from html import escape
from pathlib import Path

DESTINO = Path(__file__).resolve().parent.parent / "docs"
AZUL, VERDE, MORADO, MAR, GRIS, TINTA = "#2b5bd7", "#0f7f78", "#6b46c1", "#1f5a6b", "#8b93a7", "#0f172a"
SUAVE = {AZUL: "#e8effd", VERDE: "#e2f3f0", MORADO: "#efe9fb", MAR: "#e0eef0", GRIS: "#eef0f4"}
LETRA = "'Segoe UI',system-ui,-apple-system,'Helvetica Neue',Arial,sans-serif"
FIJA = "Consolas,'SF Mono',Menlo,'DejaVu Sans Mono',monospace"
# Íconos de línea en un cuadro de 16.
ICONOS = {
    "persona": "M8 8a2.6 2.6 0 1 0 0-5.200a2.600 2.600 0 0 0 0 5.200M3 13.500c.6-2.600 2.500-3.800 5-3.800s4.400 1.200 5 3.800",
    "capas": "M8 2.500L14 5.700L8 8.900L2 5.700ZM2.500 8.500L8 11.400L13.500 8.500M2.500 11L8 13.900L13.500 11",
    "ventana": "M2 3.500H14V12.500H2ZM2 6.300H14M4 4.900H4.100M5.800 4.900H5.900",
    "nucleo": "M8 2L13.200 5V11L8 14L2.800 11V5ZM8 6.200A1.800 1.800 0 1 0 8 9.800A1.800 1.800 0 1 0 8 6.200",
    "chispa": "M8 2L9.500 6.500L14 8L9.500 9.500L8 14L6.500 9.500L2 8L6.500 6.500Z",
    "microfono": "M8 2.200a2 2 0 0 0-2 2v3.400a2 2 0 0 0 4 0V4.200a2 2 0 0 0-2-2M3.800 7.400a4.200 4.200 0 0 0 8.400 0M8 11.600V14",
    "altavoz": "M2.500 6.200H5L8.500 3.200V12.800L5 9.800H2.500ZM10.700 6a3 3 0 0 1 0 4M12.600 4.200a5.600 5.600 0 0 1 0 7.600",
    "cursor": "M3.500 2.500L13 7L9 8.700L7.200 12.800Z",
    "cuadros": "M2.500 2.500H7V7H2.500ZM9 2.500H13.500V7H9ZM2.500 9H7V13.500H2.500ZM9 9H13.500V13.500H9Z",
    "ajustes": "M2.500 5H8M11 5H13.500M9.500 3.500V6.500M2.500 11H5M8 11H13.500M6.500 9.500V12.500",
    "disco": "M8 2.500c3 0 5 .8 5 1.900S11 6.300 8 6.300S3 5.500 3 4.400S5 2.500 8 2.500M3 4.400V11.600c0 1.100 2 1.900 5 1.900s5-.8 5-1.900V4.400M3 8c0 1.100 2 1.900 5 1.900s5-.8 5-1.900",
    "hoja": "M4 2.200H9.500L12.500 5.200V13.800H4ZM6 7.500H10.500M6 10H10.500",
}

TEXTOS = {
    "es": {
        "titulo": "Arquitectura de flexDive",
        "tu": ("Tú", "Le hablas o le escribes"),
        "so": ("Windows · Linux · macOS", "A diario en Windows; los otros, en pruebas"),
        "pc": "TU COMPUTADOR",
        "programa": ("PROGRAMA", "flexDive", "un solo proceso"),
        "capsula": ("Cápsula y ajustes", "Rust · Slint", "voz · teclado · atajo", ["Lo que ves: te escucha, muestra", "cada paso y tiene el botón Detener."]),
        "nucleo": ("Núcleo", "Rust · no depende del sistema", "órdenes · recetas", ["Separa una orden de una charla, en", "30 idiomas. Lo simple va sin IA."]),
        "cerebro": ("Cerebro", "Rust · HTTP y ACP", "suscripción o clave", ["Habla con la IA que elijas y sigue", "con otra si se acaba el cupo."]),
        "oido": ("Oído", "C++ y Rust · en tu equipo", "Parakeet · TinyASR", ["Detecta tu voz, la pasa a", "texto y sabe quién habla."]),
        "voz": ("Voz", "C++ · en tu equipo", "Supertonic", ["Te responde con una", "voz natural."]),
        "manos": ("Manos", "Rust · servidor MCP", "ver · pulsar · escribir", ["Ventanas, botones, ratón", "y teclado. Esc Esc frena."]),
        "programas": ("Tus programas", "los que ya usas", "", ["Navegador, música,", "documentos, dibujo…"]),
        "f_orden": "orden", "f_ia": "con IA", "f_texto": "texto", "f_respuesta": "respuesta", "f_directo": "al instante, sin IA", "f_pasos": "pasos de la IA",
        "f_modelos": "modelos", "f_anota": "anota cada acción", "f_sale": "orden, captura",
        "datos": "TUS DATOS · EN TU EQUIPO",
        "config": ("Configuración", "lo que eliges", "idioma · IA", ["Se guarda sola", "desde los ajustes."]),
        "modelos": ("Modelos de voz", "sin internet", "30 idiomas", ["Parakeet, TinyASR,", "Silero, Supertonic."]),
        "registro": ("Registro", "lo que hizo", "paso a paso", ["Acciones y tareas", "que ya aprendió."]),
        "pie_datos": "las claves van aparte, en tu usuario o en el llavero del sistema · el audio no se guarda",
        "red": "INTERNET · CUANDO HACE FALTA",
        "ia": ("La IA que elijas", "suscripción o clave propia", "Claude · Codex · Gemini · DeepSeek · otras", "Recibe la orden y lo que se ve en pantalla"),
        "fish": ("Fish Audio", "Otra voz, si la eliges"),
        "github": ("GitHub", "Versiones y modelos"),
        "viaje": "CÓMO VIAJA UNA ORDEN",
        "pasos": [("Te oye", "sin subir tu audio", "microfono"), ("Entiende", "¿es para mí?", "nucleo"), ("Decide", "sola o con la IA", "chispa"),
                  ("Actúa", "en tus programas", "cursor"), ("Responde", "con voz y texto", "altavoz")],
    },
    "en": {
        "titulo": "flexDive architecture",
        "tu": ("You", "Talk or type to it"),
        "so": ("Windows · Linux · macOS", "Windows daily; the others in testing"),
        "pc": "YOUR COMPUTER",
        "programa": ("PROGRAM", "flexDive", "a single process"),
        "capsula": ("Capsule and settings", "Rust · Slint", "voice · keyboard · hotkey", ["What you see: it listens, shows", "each step and has a Stop button."]),
        "nucleo": ("Core", "Rust · OS-independent", "commands · recipes", ["Tells a command from small talk in", "30 languages. Simple ones skip AI."]),
        "cerebro": ("Brain", "Rust · HTTP and ACP", "subscription or key", ["Talks to the AI you choose, and to", "another one if its quota runs out."]),
        "oido": ("Ears", "C++ and Rust · local", "Parakeet · TinyASR", ["Detect your voice, turn it", "to text, know who talks."]),
        "voz": ("Voice", "C++ · on your device", "Supertonic", ["Answers you with a", "natural voice."]),
        "manos": ("Hands", "Rust · MCP server", "see · click · type", ["Windows, buttons, mouse and", "keyboard. Esc Esc stops it."]),
        "programas": ("Your apps", "the ones you use", "", ["Browser, music,", "documents, drawing…"]),
        "f_orden": "command", "f_ia": "with AI", "f_texto": "text", "f_respuesta": "answer", "f_directo": "instant, no AI", "f_pasos": "steps from the AI",
        "f_modelos": "models", "f_anota": "logs every action", "f_sale": "text + screen",
        "datos": "YOUR DATA · ON YOUR COMPUTER",
        "config": ("Settings", "what you choose", "language · AI", ["Saved for you from", "the settings panel."]),
        "modelos": ("Speech models", "work offline", "30 languages", ["Parakeet, TinyASR,", "Silero, Supertonic."]),
        "registro": ("Log", "what it did", "step by step", ["Actions, and tasks", "it already learned."]),
        "pie_datos": "keys are kept apart, in your user account or the system keyring · audio is never stored",
        "red": "INTERNET · ONLY WHEN NEEDED",
        "ia": ("The AI you choose", "subscription or your own key", "Claude · Codex · Gemini · DeepSeek · others", "Gets the command and what is on screen"),
        "fish": ("Fish Audio", "Extra voice, if you pick it"),
        "github": ("GitHub", "Updates and models"),
        "viaje": "HOW A COMMAND TRAVELS",
        "pasos": [("Hears you", "audio stays local", "microfono"), ("Understands", "is it for me?", "nucleo"), ("Decides", "alone or with AI", "chispa"),
                  ("Acts", "in your apps", "cursor"), ("Answers", "voice and text", "altavoz")],
    },
}


def texto(x, y, t, tam=12, color=TINTA, peso=400, ancla="start", letra=None, extra=""):
    f = f' font-family="{letra}"' if letra else ""
    return f'<text x="{x}" y="{y}" font-size="{tam}" fill="{color}" font-weight="{peso}" text-anchor="{ancla}"{f}{extra}>{escape(t)}</text>'


def icono(x, y, nombre, color, lado=28):
    return (f'<rect x="{x}" y="{y}" width="{lado}" height="{lado}" rx="7" fill="{SUAVE[color]}"/>'
            f'<path transform="translate({x + (lado - 16) / 2:g} {y + (lado - 16) / 2:g})" d="{ICONOS[nombre]}" fill="none" stroke="{color}" stroke-width="1.300" stroke-linecap="round" stroke-linejoin="round"/>')


def caja(x, y, w, h, punteada=False):
    borde = 'stroke="#c3cbd9" stroke-dasharray="4 3" fill="#fbfcfe"' if punteada else 'stroke="#d5deed" fill="#fff" filter="url(#sombra)"'
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="9" {borde}/>'


def tarjeta(x, y, w, h, nombre, color, datos, punteada=False):
    titulo, sub, codigo, cuerpo = datos
    s = caja(x, y, w, h, punteada) + icono(x + 13, y + 13, nombre, color)
    s += texto(x + 51, y + 24, titulo, 13.5, TINTA, 700) + texto(x + 51, y + 41, sub, 11, color, 600)
    if codigo:
        s += texto(x + 51, y + 57, codigo, 10.5, color, letra=FIJA)
    for i, linea in enumerate(cuerpo):
        s += texto(x + 14, y + h - 27 + i * 15, linea, 11, "#475569")
    return s


def grupo(x, y, w, h, color, fondo):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="12" fill="{fondo}" stroke="{color}" stroke-opacity=".65" stroke-dasharray="4 3"/>'


def pildora(x, y, t, color):
    w = round(len(t) * 8.3 + 24)
    return (f'<rect x="{x}" y="{y - 11}" width="{w}" height="22" rx="11" fill="{color}"/>'
            + texto(x + w / 2, y + 4, t, 10.5, "#fff", 700, "middle", extra=' letter-spacing="1"'))


def flecha(d, color, punteada=False):
    guion = ' stroke-dasharray="5 4"' if punteada else ""
    return f'<path d="{d}" fill="none" stroke="{color}" stroke-width="1.600"{guion} marker-end="url(#p{color[1:]})"/>'


def rotulo(x, y, t, color, fondo="#fff"):
    w = round(len(t) * 6 + 12)
    return f'<rect x="{x - w / 2:g}" y="{y - 9}" width="{w}" height="18" rx="5" fill="{fondo}"/>' + texto(x, y + 4, t, 10.5, color, 700, "middle")


def dibujo(idioma):
    t = TEXTOS[idioma]
    s = [f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1064 902" font-family="{LETRA}" role="img" aria-label="{t["titulo"]}"><title>{t["titulo"]}</title><defs>'
         '<filter id="sombra" x="-.1" y="-.1" width="1.200" height="1.300"><feDropShadow dx="0" dy="1" stdDeviation="1.500" flood-color="#1e293b" flood-opacity=".08"/></filter>'
         + "".join(f'<marker id="p{c[1:]}" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto"><path d="M0 0L8 4L0 8Z" fill="{c}"/></marker>' for c in (AZUL, VERDE, MORADO, GRIS))
         + '</defs><rect width="1064" height="902" rx="14" fill="#fff"/>']
    a = s.append
    # Contenedores
    a(grupo(36, 116, 992, 374, AZUL, "#f4f7fe"))
    a(grupo(54, 152, 956, 146, AZUL, "#fbfcff"))
    a(grupo(36, 540, 560, 190, MAR, "#f1f7f7"))
    a(grupo(626, 540, 402, 190, VERDE, "#f1f8f6"))
    a(grupo(36, 780, 992, 104, GRIS, "#f6f7f9"))
    # Flechas (debajo de las tarjetas)
    a(flecha("M205 78V171", AZUL))
    a(flecha("M336 226H409", AZUL)); a(rotulo(372, 212, t["f_orden"], AZUL, "#fbfcff"))
    a(flecha("M672 226H729", AZUL)); a(rotulo(700, 212, t["f_ia"], AZUL, "#fbfcff"))
    a(flecha("M150 356V285", VERDE)); a(rotulo(150, 326, t["f_texto"], VERDE, "#f4f7fe"))
    a(flecha("M312 284V355", MORADO)); a(rotulo(312, 326, t["f_respuesta"], MORADO, "#f4f7fe"))
    a(flecha("M560 284V355", VERDE)); a(rotulo(548, 326, t["f_directo"], VERDE, "#f4f7fe"))
    a(flecha("M860 284V318Q860 326 852 326H716Q708 326 708 334V355", AZUL)); a(rotulo(784, 326, t["f_pasos"], AZUL, "#f4f7fe"))
    a(flecha("M734 412H789", VERDE))
    a(flecha("M74 226H54Q46 226 46 234V506Q46 514 54 514H197Q205 514 205 522V565", AZUL))
    a(flecha("M256 566V469", VERDE)); a(flecha("M340 566V469", VERDE)); a(rotulo(298, 514, t["f_modelos"], VERDE))
    a(flecha("M548 468V565", MORADO)); a(rotulo(520, 514, t["f_anota"], MORADO))
    a(flecha("M992 226H1011Q1019 226 1019 234V506Q1019 514 1011 514H923Q915 514 915 522V563", VERDE)); a(rotulo(968, 514, t["f_sale"], VERDE))
    # Rótulos de los contenedores
    a(pildora(50, 116, t["pc"], AZUL)); a(pildora(50, 540, t["datos"], MAR)); a(pildora(640, 540, t["red"], VERDE)); a(pildora(50, 780, t["viaje"], GRIS))
    p, q, r = t["programa"]
    a(f'<rect x="732" y="141" width="260" height="22" rx="11" fill="#fff" stroke="{AZUL}"/><text x="862" y="156" font-size="10.500" fill="{AZUL}" font-weight="700" text-anchor="middle">{p} <tspan font-family="{FIJA}">{q}</tspan> · {r}</text>')
    # Arriba
    a(caja(74, 18, 262, 60)); a(icono(87, 34, "persona", AZUL)); a(texto(125, 44, t["tu"][0], 13.5, TINTA, 700)); a(texto(125, 61, t["tu"][1], 11, "#475569"))
    a(caja(730, 18, 262, 60, True)); a(icono(743, 34, "capas", GRIS)); a(texto(781, 44, t["so"][0], 13, TINTA, 700)); a(texto(781, 61, t["so"][1], 10.5, "#475569"))
    # El programa y sus procesos
    a(tarjeta(74, 172, 262, 112, "ventana", AZUL, t["capsula"]))
    a(tarjeta(410, 172, 262, 112, "nucleo", MAR, t["nucleo"]))
    a(tarjeta(730, 172, 262, 112, "chispa", AZUL, t["cerebro"]))
    a(tarjeta(74, 356, 196, 112, "microfono", VERDE, t["oido"]))
    a(tarjeta(290, 356, 196, 112, "altavoz", MORADO, t["voz"]))
    a(tarjeta(520, 356, 214, 112, "cursor", VERDE, t["manos"]))
    a(tarjeta(790, 356, 202, 112, "cuadros", GRIS, t["programas"], True))
    # Datos
    a(tarjeta(56, 566, 168, 112, "ajustes", AZUL, t["config"]))
    a(tarjeta(236, 566, 168, 112, "disco", VERDE, t["modelos"]))
    a(tarjeta(416, 566, 168, 112, "hoja", MORADO, t["registro"]))
    a(texto(316, 706, t["pie_datos"], 10.5, "#475569", ancla="middle"))
    # Internet
    ia, fish = t["ia"], t["fish"]
    a(caja(646, 564, 362, 84)); a(icono(659, 577, "chispa", VERDE)); a(texto(697, 584, ia[0], 13.5, TINTA, 700)); a(texto(697, 601, ia[1], 11, VERDE, 600))
    a(texto(697, 617, ia[2], 10.5, VERDE, letra=FIJA)); a(texto(697, 636, ia[3], 11, "#475569"))
    for x, w, ic, (nombre, que), opcional in ((646, 172, "disco", t["github"], False), (828, 180, "altavoz", fish, True)):
        a(caja(x, 660, w, 54, opcional)); a(icono(x + 10, 673, ic, GRIS if opcional else VERDE)); a(texto(x + 46, 683, nombre, 13, TINTA, 700)); a(texto(x + 46, 701, que, 10.5, "#475569"))
    # El viaje
    for i, (nombre, detalle, ic) in enumerate(t["pasos"]):
        x = 56 + i * 196
        if i:
            a(flecha(f"M{x - 28}  834H{x - 1}", GRIS, True))
        a(caja(x, 806, 168, 56)); a(icono(x + 11, 820, ic, GRIS)); a(texto(x + 48, 831, nombre, 13, TINTA, 700)); a(texto(x + 48, 848, detalle, 11, "#475569"))
    a("</svg>\n")
    return "".join(s)


if __name__ == "__main__":
    DESTINO.mkdir(exist_ok=True)
    for idioma in TEXTOS:
        (DESTINO / f"arquitectura.{idioma}.svg").write_text(dibujo(idioma), encoding="utf-8", newline="\n")
