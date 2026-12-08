# Render pages from the committed per-platform snapshot of ui-tokens.yaml.
from functools import cache
import html
import json
import math
import os
import re
import sys
from pathlib import Path

E = html.escape
data_path = os.environ.get("BALE_MOCK_DATA")
data_file = Path(data_path).expanduser().resolve() if data_path else None
data = json.loads(data_file.read_text(encoding="utf-8")) if data_file else {}


def sample(key, placeholder):
    return data.get(key, placeholder)


def art_uri(path):
    return (data_file.parent / path).as_uri()


def artwork(path, style, classes="", label=""):
    attrs = f"class='{classes}' style='{style}"
    if path:
        return f"<img {attrs}' src='{E(art_uri(path))}' alt='{E(label)}'>"
    return f"<div {attrs};background:#36383d'>{E(label)}</div>"


def sample_cards(key, count):
    return sample(key, [{"title": f"Title {i+1}"} for i in range(count)])


name = sys.argv[1] if len(sys.argv) > 1 else "xbox"
snapshot = Path(__file__).resolve().with_name("tokens") / f"ui-tokens.{name}.json"
if not name.isidentifier() or not snapshot.is_file():
    raise SystemExit(f"No UI tokens for {name!r}. Run uv run docs/ui/ui-tokens.py all.")
SPEC = json.loads(snapshot.read_text(encoding="utf-8"))
TOK, D, P, COLORS, ACCENT = (SPEC[key] for key in ("tokens", "derived", "pages", "colors", "accent"))
W,H = SPEC["platform"]["canvas"]
STEP = SPEC["platform"]["step"]
u = SPEC["unit"]
MODE = sys.argv[2] if len(sys.argv) > 2 else "peek"
PEEK = MODE in ("peek", "cut", "safe")


def fl(value):
    return math.floor(value / STEP) * STEP


def text(kind):
    style = TOK["text"][kind]
    return style["size"], style["line"]


def lookup(tree, path):
    for key in path.split("."):
        tree = tree[key]
    return tree


def color(path):
    value = lookup(COLORS, path).lower()
    if all(value[i] == value[i+1] for i in (1, 3, 5)):
        return value[0] + value[1::2]
    return value


def _hex(value):
    value = value.strip().lower()
    if not value.startswith("#") or any(ch not in "0123456789abcdef" for ch in value[1:]):
        return None
    if len(value) == 4:
        return "#" + "".join(ch * 2 for ch in value[1:])
    return value if len(value) == 7 else None
def _rgb(h):
    h = _hex(h)
    return [int(h[i:i+2],16) for i in (1,3,5)]


def alpha(value):
    return f"{value:g}".lstrip("0") or "0"


def rgba(color, opacity):
    return f'rgba({",".join(map(str, _rgb(color)))},{alpha(opacity)})'


def fill(path):
    value = lookup(COLORS, path)
    return rgba(value["color"], value["alpha"])


SL,SR,T,B = (int(x) if x % 1 == 0 else x for x in (D[key] for key in ("safe_left", "safe_right", "safe_top", "safe_bottom")))
# Keep the original numeric formatting of canvas x coordinates in the HTML.
L,R = float(D["content_left"]), float(D["content_right"])
G_S,G_M,G_L = (TOK["gap"][key] for key in ("S", "M", "L"))
TXT = {"cap": text("caption"), "body": text("body"), "head": text("heading")}
BTN_H,TAB_H,BAR_H = (TOK[key] for key in ("button_height", "tab_height", "top_bar_height"))
RAD,POSTER_RAD = (TOK["radius"][key] for key in ("card", "poster"))
RING_OFF,RING_W = TOK["focus"]["offset"], TOK["focus"]["line"]
PROGRESS_TINT = color("progress_tint")
PAGE_BG, WHITE, INK = (color(key) for key in ("page_background", "text.primary", "fill.focused_text"))
SECONDARY, TERTIARY, QUATERNARY = (color(f"text.{key}") for key in ("secondary", "tertiary", "quaternary"))
FOCUSED_FILL = color("fill.focused")
REST_FILL, PILL_FILL, TAB_FILL = (fill(f"fill.{kind}") for kind in ("rest", "pill", "selected_tab"))
FOCUS_STYLE = f"background:{FOCUSED_FILL};color:{INK};font-weight:600"
PILL_STYLE = f"background:{PILL_FILL};color:{SECONDARY}"
PILL_SELECTED_FILL = rgba(WHITE, COLORS["pill"]["selected_alpha"])
def pill_style(selected=False, focused=False):
    # B.4 Pills: selected/active = firmer pill + white label; focus = white outline inside the pill. No fill, bold or accent.
    bg = PILL_SELECTED_FILL if selected else PILL_FILL
    label = WHITE if selected or focused else rgba(WHITE, COLORS["pill"]["label_alpha"])
    cursor = f"box-shadow:inset 0 0 0 {RING_W}px {color('focus_ring')};" if focused else ""
    return f"background:{bg};color:{label};font-weight:400;{cursor}"
FADE_CLEAR = rgba("#000000", COLORS["edge_fade"]["clear_alpha"])
FADE_OPAQUE = "#000" if COLORS["edge_fade"]["opaque_alpha"] == 1 else rgba("#000000", COLORS["edge_fade"]["opaque_alpha"])


# The accent sheet can preview a server accent. The contrast algorithm uses the draft rules in the snapshot.
ACCENT_DEFAULT = ACCENT["default"].lower()
SURFACES = tuple(color(path) for path in ACCENT["surfaces"])
def _to(r): return '#'+''.join(f'{max(0,min(255,round(v))):02x}' for v in r)
def luminance(h):
    f=lambda c: c/12.92 if c<=0.04045 else ((c+0.055)/1.055)**2.4
    r,g,b=(f(v/255) for v in _rgb(h)); return .2126*r+.7152*g+.0722*b
def contrast(a,b):
    x,y=sorted((luminance(a),luminance(b)),reverse=True); return (x+.05)/(y+.05)
def mix(a,b,t): return _to([x+(y-x)*t for x,y in zip(_rgb(a),_rgb(b))])
def accent_set(stored):
    base = _hex(stored or '') or ACCENT_DEFAULT
    tint = ACCENT["tint_alpha"]
    grounds = list(SURFACES)
    if ACCENT["include_tinted_surfaces"]:
        grounds.extend(mix(surface, base, tint) for surface in SURFACES)
    steps = ACCENT["mix_steps"]
    towards = ACCENT["lighten_toward"].lower()
    ratios = ACCENT["contrast"]

    pill_grounds = [mix(color(surface), WHITE, opacity)
                    for surface in ("page_background", "surface.panel")
                    for opacity in (COLORS["fill"]["pill"]["alpha"], COLORS["pill"]["selected_alpha"])]

    def lighten(need, backgrounds):
        for k in range(steps + 1):
            candidate = mix(base, towards, k / steps)
            if all(contrast(candidate, ground) >= need for ground in backgrounds):
                return candidate
        return towards

    mark = lighten(ratios["mark"], grounds)
    light, dark, fallback = (ACCENT["ink"][key].lower() for key in ("light", "dark", "fallback"))
    w,d = contrast(light,mark),contrast(dark,mark)
    ink = light if w >= d else dark
    if max(w,d) < ratios["ink"]:
        ink = fallback
    import colorsys
    rule = ACCENT["backdrop"]
    hue, saturation, value = colorsys.rgb_to_hsv(*(x/255 for x in _rgb(base)))
    clipped = colorsys.hsv_to_rgb(hue, min(saturation, rule["max_saturation"]),
                                 min(max(value, rule["min_value"]), rule["max_value"]))
    candidates = (mix(_to([x * 255 for x in clipped]), color(rule["mix_toward"]), k / steps)
                  for k in range(steps + 1))
    back = next(c for c in candidates if contrast(rule["text"], c) >= ratios["backdrop"])
    return {'base':base,'text':lighten(ratios["text"], grounds + pill_grounds),'mark':mark,'tint':rgba(base, tint),'ink':ink,'backdrop':back}
ACC=accent_set(os.environ.get('BALE_ACCENT',ACCENT_DEFAULT))

BADGE_FS = fl(4*u)  # Experimental badge styles use their own metrics.
BAND=os.environ.get('HOME_BAND','empty'); BADGES=os.environ.get('BADGES','all'); BSTYLE=os.environ.get('BSTYLE','pill'); FLOOR=os.environ.get('FLOOR','')=='1'; TAG=os.environ.get('TAG','')
SYN=int(os.environ.get('SYN', TOK["count"]["synopsis_lines"]))
SLOT_KINDS = {"poster": "poster", "land": "wide", "cast": "cast", "calendar": "calendar_wide"}
POSTER_OVERRIDE = os.environ.get("POSTER_MIN")


def fit(kind):
    slot = D["slots"][SLOT_KINDS[kind]]
    if kind != "poster" or POSTER_OVERRIDE is None:
        return slot["count"], slot["width"], [float(x) for x in slot["left_positions"]]

    # The historical render experiment may override only the poster minimum.
    minimum = fl(float(POSTER_OVERRIDE) * u)
    n = math.floor((R-L+G_M)/(minimum+G_M))
    w = fl((R-L-(n-1)*G_M)/n)
    left = L + fl((R-L-n*w-(n-1)*G_M)/2)
    return n, w, [left + i*(w+G_M) for i in range(n)]


def height(kind):
    if kind == "poster" and POSTER_OVERRIDE is not None:
        return fl(fit(kind)[1] / TOK["aspect"]["poster"])
    return D["art"][SLOT_KINDS[kind] + "_height"]


def pitch(kind):
    if kind == "poster" and POSTER_OVERRIDE is not None:
        return fit(kind)[1] + G_M
    return D["slots"][SLOT_KINDS[kind]]["pitch"]


def rows():
    rows = D["rows"]
    return {"poster": rows["poster"] + height("poster") - D["art"]["poster_height"],
            "land": rows["wide"], "episodes": rows["episodes"], "cast": rows["cast"]}


LINE = D["first_row_line"] if POSTER_OVERRIDE is None else B - max(rows().values())
BACKDROP_LEFT = float(P["backdrop"]["left"])
BACKDROP_WIDTH = float(P["backdrop"]["width"])
BACKDROP_BOTTOM = P["backdrop"]["height"] + LINE - D["first_row_line"]


def infobox():
    bands = P["info"]
    delta = LINE - D["first_row_line"]
    syn_delta = (SYN - TOK["count"]["synopsis_lines"]) * TXT["body"][1]
    source = {"buttons": ("buttons", delta, delta), "details": ("details", delta, delta),
              "syn": ("synopsis", delta - syn_delta, delta), "meta": ("metadata", delta - syn_delta, delta - syn_delta),
              "logo": ("logo", delta - syn_delta, delta - syn_delta)}
    ib = {key: (bands[band]["top"] + top_shift, bands[band]["bottom"] + bottom_shift)
          for key, (band, top_shift, bottom_shift) in source.items()}
    if delta or syn_delta:
        bottom = ib["logo"][1]
        available = max(0, bottom - D["top_bar_bottom"] - G_M)
        cap = min(available, TOK["logo_slot_max_height"])
        ib["logo"] = (bottom - fl(math.floor(cap/u)*u), bottom)
    return ib


IB=infobox()
S=1920/W
FONTS=Path(__file__).resolve().parents[2]/'src'/'Bale.Xbox'/'Assets'/'Fonts'
# Card badges, ui-spec §2.3 rule 5 (web preset Classic at the 185-unit reference poster, × card width ÷ 185).
# Plus Jakarta Sans metrics (font units; Bale.Core CardOverlayMetrics, checked against the font by a test):
JAKARTA_UPM, JAKARTA_ASC, JAKARTA_DESC, JAKARTA_CAP = 1000, 1038, 222, 745
def badge_metrics(card_w):
    k=card_w/TOK["badge_reference_width"]; f=10*k
    return dict(f=f, pad_b=2*k, pad_i=8*k, border=0.5, gap=4*k, inset=8*k, h=f+2*(2*k+0.5),
                # "caps centred": the normal line box (ascent + descent) is pulled into the font-size-tall text box
                # so the capitals' middle sits on the box's middle (same margins as the app).
                mt=f*(0.5-(JAKARTA_ASC-JAKARTA_CAP/2)/JAKARTA_UPM),
                lh=f*(JAKARTA_ASC+JAKARTA_DESC)/JAKARTA_UPM)
def badge(t, m):
    mb=m['f']-m['lh']-m['mt']
    return (f"<div style='height:{m['h']}px;padding:{m['pad_b']}px {m['pad_i']}px;border-radius:{m['h']/2}px;"
            f"background:rgba(0,0,0,.6);border:{m['border']}px solid rgba(255,255,255,.15);box-sizing:border-box;"
            f"font-family:\"Plus Jakarta Sans\";font-size:{m['f']}px;font-weight:600;letter-spacing:.025em;color:#fff;"
            f"text-transform:uppercase'><div style='height:{m['f']}px;overflow:visible'><div style='line-height:{m['lh']}px;"
            f"margin:{m['mt']}px 0 {mb}px;white-space:nowrap'>{t}</div></div></div>")
def badges(o, x, y, w, h, top, bot):
    m=badge_metrics(w)
    o.append(f"<div class=a style='left:{x+m['inset']}px;top:{y+m['inset']}px;display:flex;flex-direction:column;gap:{m['gap']}px;align-items:flex-start'>{''.join(badge(t,m) for t in top)}</div>")
    if bot: o.append(f"<div class=a style='left:{x+m['inset']}px;top:{y+h-m['inset']-m['h']}px'>{badge(bot,m)}</div>")
def css():
    font = data.get("font")
    font_face = (f'@font-face{{font-family:Inter;src:url("{art_uri(font)}")}}' if font
                 else f'@font-face{{font-family:Inter;src:url("{(FONTS / "InterVariable.ttf").as_uri()}")}}')
    font_face += f'@font-face{{font-family:"Plus Jakarta Sans";src:url("{(FONTS / "PlusJakartaSans.ttf").as_uri()}")}}'
    return f"""{font_face}*{{margin:0;padding:0;box-sizing:border-box}}body{{width:1920px;height:1080px;overflow:hidden;background:{PAGE_BG};font-family:Inter,system-ui,sans-serif}}#c{{position:absolute;left:0;top:0;width:{W}px;height:{H}px;transform:scale({S});transform-origin:0 0;overflow:hidden;color:{WHITE}}}.a{{position:absolute}}.row{{position:absolute;display:flex;gap:{G_S}px;align-items:center}}
.btn{{height:{BTN_H}px;border-radius:{BTN_H/2}px;padding:0 {8*u}px;display:flex;align-items:center;gap:{G_S}px;font-size:{TXT['body'][0]}px;font-weight:600;background:{REST_FILL};white-space:nowrap}}.btn.p{{background:{FOCUSED_FILL};color:{INK}}}.btn.ic{{width:{BTN_H}px;padding:0;justify-content:center}}
.ring{{outline:{RING_W}px solid {color("focus_ring")};outline-offset:{RING_OFF}px}}.t{{font-size:{TXT['body'][0]}px;line-height:{TXT['body'][1]}px}}.cap{{font-size:{TXT['cap'][0]}px;line-height:{TXT['cap'][1]}px;color:{QUATERNARY}}}.h{{font-size:{TXT['head'][0]}px;line-height:{TXT['head'][1]}px;font-weight:600}}"""
SVG={'play':"<path d='M7 4.5v15l12-7.5z' fill='currentColor'/>",'restart':"<path d='M12 5a7 7 0 1 1-6.6 4.7' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round'/><path d='M4 4v6h6' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'/>",'trailer':"<rect x='3' y='6' width='13' height='12' rx='2' fill='none' stroke='currentColor' stroke-width='2'/><path d='M16 10l5-3v10l-5-3z' fill='currentColor'/>",'plus':"<path d='M12 5v14M5 12h14' stroke='currentColor' stroke-width='2.2' stroke-linecap='round'/>",'more':"<circle cx='5' cy='12' r='2' fill='currentColor'/><circle cx='12' cy='12' r='2' fill='currentColor'/><circle cx='19' cy='12' r='2' fill='currentColor'/>",'check':"<path d='M5 12.5l4.5 4.5L19 7.5' fill='none' stroke='currentColor' stroke-width='2.4' stroke-linecap='round' stroke-linejoin='round'/>"}
ico=lambda n,s=None: f"<svg width='{s or TOK["button_icon_size"]}' height='{s or TOK["button_icon_size"]}' viewBox='0 0 24 24' style='flex:none'>{SVG[n]}</svg>"
DOT=" &nbsp;·&nbsp; "
def backdrop(o, item):
    middle, clear = (float(P["backdrop"][key]) for key in ("middle_scrim_x", "clear_from_x"))
    o.append(artwork(item.get("backdrop"), f"right:0;top:0;width:{BACKDROP_WIDTH}px;height:{BACKDROP_BOTTOM}px;object-fit:cover;object-position:right top", "a"))
    o.append(f"<div class=a style='inset:0;background:linear-gradient(90deg,{PAGE_BG} {BACKDROP_LEFT}px,{rgba(PAGE_BG, COLORS["backdrop"]["middle_alpha"])} {middle}px,{rgba(PAGE_BG, 0)} {clear}px)'></div>")
    o.append(f"<div class=a style='inset:0;background:linear-gradient(180deg,{rgba(PAGE_BG, 0)} {IB['details'][0]}px,{rgba(PAGE_BG, COLORS["backdrop"]["row_alpha"])} {LINE}px,{PAGE_BG} {BACKDROP_BOTTOM}px)'></div>")
@cache
def lucide_paths(name):
    svg = Path(__file__).with_name("icons") / "lucide" / f"{name}.svg"
    source = re.sub(r"<!--.*?-->", "", svg.read_text(encoding="utf-8"), flags=re.S)
    return source.split(">", 1)[1].rsplit("</svg>", 1)[0].strip()


def lucide(name, size, stroke=2, color="currentColor"):
    return (f"<svg aria-hidden='true' width='{size}' height='{size}' viewBox='0 0 24 24' "
            f"fill='none' stroke='{color}' stroke-width='{stroke}' stroke-linecap='round' "
            f"stroke-linejoin='round' style='display:block;flex:none'>{lucide_paths(name)}</svg>")


TOPBAR_FOCUS = os.environ.get("TOPBAR_FOCUS", "")
LIBRARY_ICONS = {
    "Movies": "film", "Series": "tv", "Music": "music",
    "Audiobooks": "book-headphones", "Mixed": "layers",
}


def topbar(o, sel, focus=TOPBAR_FOCUS, library_tabs=("Movies", "Series")):
    tb = COLORS["top_bar"]
    state = "focused" if focus else "rest"
    ws = tb["wordmark_shadow"]
    font_size = TXT["body"][0]
    icon_size = TOK["top_bar_icon_size"]
    inset = (BAR_H - icon_size) / 2
    mark_height = TOK["top_bar_mark_height"]
    inter = TOK["inter"]
    ascent = font_size * inter["ascent"] / inter["units_per_em"]
    descent = font_size * inter["descent"] / inter["units_per_em"]
    baseline = (BAR_H + ascent - descent) / 2

    def mark(left, top):
        return (f"<span aria-hidden='true' class=a style='left:{left}px;right:{left}px;top:{top}px;"
                f"height:{mark_height}px;border-radius:{mark_height/2}px;background:{ACC['mark']}'></span>")

    def tab(label, glyph):
        current, focused = label == sel, label == focus
        pill = rgba(tb["pill"]["color"], tb["current_pill" if current else "pill"][f"alpha_{state}"])
        ink = tb["label"]["color"] if current else rgba(tb["label"]["color"], tb["label"][f"other_alpha_{state}"])
        icon = lucide(glyph, icon_size, color=ink)
        if focused:
            label_gap = TOK["top_bar_label_gap"]
            end_padding = TOK["top_bar_label_end_padding"]
            layout = (f"gap:{label_gap}px;padding:0 {end_padding}px 0 {inset}px;"
                      f"box-shadow:inset 0 0 0 {TOK['top_bar_cursor']}px {tb['cursor']};")
            underline = mark(0, (BAR_H - baseline - mark_height) / 2 + ascent) if current else ""
            content = f"{icon}<span style='position:relative;white-space:nowrap'>{E(label)}{underline}</span>"
        else:
            layout = f"width:{BAR_H}px;justify-content:center;"
            # Reserve the 4–20 span on the 24-unit grid and centre the mark below the Lucide ink.
            ink_bottom = inset + icon_size * 22 / 24
            underline = mark(inset + icon_size * 4 / 24, (ink_bottom + BAR_H - mark_height) / 2)
            content = icon + (underline if current else "")
        return (f"<div role='button' aria-label='{E(label)}' style='position:relative;display:flex;align-items:center;"
                f"height:{BAR_H}px;border-radius:{BAR_H/2}px;background:{pill};font-size:{font_size}px;"
                f"color:{ink};{layout}'>{content}</div>")

    o.append(f"<div class=a style='left:{L}px;top:{T}px;height:{BAR_H}px;line-height:{BAR_H}px;font-size:{font_size}px;"
             f"font-weight:700;letter-spacing:{2*u}px;color:{tb['wordmark']};text-shadow:0 0 "
             f"{TOK['top_bar_wordmark_shadow_blur']}px {rgba(ws['color'], ws['alpha'])}'>BALE</div>")
    tabs = [("Search", "search"), ("Home", "house"), *((label, LIBRARY_ICONS[label]) for label in library_tabs),
            ("For You", "sparkles"), ("Calendar", "calendar")]
    o.append(f"<div class=row style='left:{W/2}px;top:{T}px;transform:translateX(-50%)'>"
             f"{''.join(tab(label, glyph) for label, glyph in tabs)}</div>")
    o.append(f"<div class=a style='left:{R-BAR_H}px;top:{T}px;width:{BAR_H}px;height:{BAR_H}px;border-radius:50%;"
             f"background:#c77d3a;font-size:{font_size}px;font-weight:700;text-align:center;line-height:{BAR_H}px'>B</div>")


def backbar(o, focus=False):
    """B.4 Back bar: the top bar of pushed pages: the wordmark, and a Back button built like a top-bar tab."""
    tb = COLORS["top_bar"]
    state = "focused" if focus else "rest"
    font_size = TXT["body"][0]
    icon_size = TOK["top_bar_icon_size"]
    inset = (BAR_H - icon_size) / 2
    ws = tb["wordmark_shadow"]
    o.append(f"<div class=a style='left:{L}px;top:{T}px;height:{BAR_H}px;line-height:{BAR_H}px;font-size:{font_size}px;"
             f"font-weight:700;letter-spacing:{2*u}px;color:{tb['wordmark']};text-shadow:0 0 "
             f"{TOK['top_bar_wordmark_shadow_blur']}px {rgba(ws['color'], ws['alpha'])}'>BALE</div>")
    pill = rgba(tb["pill"]["color"], tb["pill"][f"alpha_{state}"])
    ink = tb["label"]["color"] if focus else rgba(tb["label"]["color"], tb["label"][f"other_alpha_{state}"])
    icon = lucide("undo-2", icon_size, color=ink)
    if focus:
        layout = (f"gap:{TOK['top_bar_label_gap']}px;padding:0 {TOK['top_bar_label_end_padding']}px 0 {inset}px;"
                  f"box-shadow:inset 0 0 0 {TOK['top_bar_cursor']}px {tb['cursor']};")
        content = f"{icon}<span style='white-space:nowrap'>Back</span>"
    else:
        layout = f"width:{BAR_H}px;justify-content:center;"
        content = icon
    # The outer edge stays on the content edge; focused, the pill grows toward the centre.
    o.append(f"<div role='button' aria-label='Back' class=a style='right:{W-R}px;top:{T}px;display:flex;"
             f"align-items:center;height:{BAR_H}px;border-radius:{BAR_H/2}px;background:{pill};font-size:{font_size}px;"
             f"color:{ink};{layout}'>{content}</div>")


# Text on artwork shadow (ui-tokens "Text on artwork shadow", owner 12-08): every text drawn straight on artwork.
def art_shadow():
    t, c = TOK["artwork_text_shadow"], COLORS["artwork_text_shadow"]
    rgb = ",".join(str(int(c["color"][i:i+2], 16)) for i in (1, 3, 5))
    return (f"text-shadow:0 {t['offset_y']}px {t['blur']}px rgba({rgb},{c['alpha']}),"
            f"0 0 {t['contact_blur']}px rgba({rgb},{c['contact_alpha']});")
# Rating boxes (ui-pages B.1 "Ratings on the metadata line", owner 12-08): the source's two colours, contrast outline.
DEFAULT_RATINGS = [("imdb", "7.6", None), ("tmdb", "7.4", None)]
def rating_box(source, score, name=None):
    b, c = TOK["rating_box"], COLORS["rating"].get(source, COLORS["rating"]["other"])
    if source not in COLORS["rating"]: name = name or source.upper()
    a = c.get("outline_alpha", 1)
    ol = c["outline"] if a == 1 else "rgba(%s,%s)" % (",".join(str(int(c["outline"][i:i+2], 16)) for i in (1, 3, 5)), a)
    text = E(f"{name} {score}" if name else score)
    ink = (f"background:linear-gradient(90deg,{c['ink']},{c['ink_to']});-webkit-background-clip:text;background-clip:text;color:transparent"
           if c.get("ink_to") else f"color:{c['ink']}")
    return (f"<span style='display:inline-block;vertical-align:middle;height:{b['height']}px;line-height:{b['height']}px;"
            f"padding:0 {b['padding_x']}px;border-radius:{b['radius']}px;background:{c['fill']};"
            f"box-shadow:inset 0 0 0 {b['outline']}px {ol};text-shadow:none;font-family:\"Plus Jakarta Sans\";font-weight:700;"
            f"font-size:{TXT['cap'][0]}px'><span style='{ink}'>{text}</span></span>")
def info(o, item, buttons=None, focus=None):
    top, bottom = IB["logo"]
    max_width = float(P["info"]["logo_max_width"])
    image = item.get("logo")
    size = f"max-width:{max_width}px" if image else f"width:{max_width}px;display:grid;place-items:center"
    o.append(artwork(image, f"left:{L}px;top:{top}px;{size};height:{bottom-top}px;object-fit:contain;object-position:left bottom;font-size:{12*u}px", "a", item["title"]))
    parts = [E(m) for m in item["meta"] if not str(m).startswith("★")]
    ratings = item.get("ratings") or DEFAULT_RATINGS
    meta = DOT.join(parts + [rating_box(*r) for r in ratings[:2]])
    syn = item["synopsis"]
    details = E(item["credits"]) + DOT + f"<span style='color:{TERTIARY}'>{DOT.join(map(E, item['details']))}</span>"
    o.append(f"<div class='a t' style='left:{L}px;top:{IB['meta'][0]}px;color:{SECONDARY};white-space:nowrap;{art_shadow()}'>{meta}</div>")
    o.append(f"<div class='a t' style='left:{L}px;top:{IB['syn'][0]}px;width:{P["info"]["synopsis_width"]}px;color:{WHITE};{art_shadow()}display:-webkit-box;-webkit-line-clamp:{SYN};-webkit-box-orient:vertical;overflow:hidden'>{E(syn)}</div>")
    o.append(f"<div class='a t' style='left:{L}px;top:{IB['details'][0]}px;color:{QUATERNARY};white-space:nowrap;{art_shadow()}'>{details}</div>")
    if buttons:
        bs=""
        for i,(k,l,ic,sub,prog) in enumerate(buttons):
            edge=f"{prog*100:g}%"
            tint=f" style='background-image:linear-gradient(to right,{PROGRESS_TINT} {edge},{FOCUSED_FILL} {edge})'" if k=='p' and prog else ""
            bs+=f"<div class='btn {k}{' ic' if not l else ''}{' ring' if focus==i else ''}'{tint}>{ico(ic)}{f'<span style=transform:translateY(-{D["label"]["margin_bottom"]/2}px)>{E(l)}</span>' if l else ''}{f'<span style=font-weight:500;color:#555>{E(sub)}</span>' if sub else ''}</div>"
        o.append(f"<div class=row style='left:{L}px;top:{IB['buttons'][0]}px'>{bs}</div>")
# Edge fade (ui-spec §2.3 rule 4): one fixed mask per scrolling row or grid, opaque inside the safe area (focus rings end on
# the safe lines), linear to 0 across the margin to every screen edge, the same on all four sides. EdgeFadeMaskTests mirror
# these numbers.
def edge_fade():
    # Keep the summary's axis and edge order. Pairs are [opaque, clear].
    return {axis: {edge: [int(x) if x % 1 == 0 else x for x in D["fade"][axis][edge]]
                   for edge in ("start", "end")} for axis in ("row", "grid")}
def row_mask():
    # The row's layer spans the canvas, so the stops are canvas positions; the cards move under it.
    m={'peek':f"linear-gradient(90deg,{FADE_CLEAR} 0,{FADE_OPAQUE} {SL}px,{FADE_OPAQUE} {SR}px,{FADE_CLEAR} {W}px)",'cut':"none",
       'safe':f"linear-gradient(90deg,{FADE_CLEAR} {SL}px,{FADE_OPAQUE} {SL}px,{FADE_OPAQUE} {SR}px,{FADE_CLEAR} {SR}px)"}.get(MODE,"none")
    return f"-webkit-mask-image:{m};"
def grid_mask(header_bottom=None, first_art_top=None):
    # Header-aligned grids use their own top fade.
    start = "0" if header_bottom is None else f"{header_bottom}px"
    opaque = T if first_art_top is None else first_art_top
    return f"-webkit-mask-image:linear-gradient(180deg,{FADE_CLEAR} {start},{FADE_OPAQUE} {opaque}px,{FADE_OPAQUE} {B}px,{FADE_CLEAR} {H}px);"
def masked(o, parts, mask):
    o.append(f"<div class=a style='left:0;top:0;width:{W}px;height:{H}px;{mask}'>{''.join(parts)}</div>")

def cards(o,kind,heading,items,y,focus=None,prog=None,checks=(),numbered=False,remaining=None,scroll=0):
    # `scroll` whole pitches: the row has moved left, so the card before the first slot shows in the left margin.
    n,w,xs=fit(kind); h=height(kind); stride=pitch(kind)
    if heading: o.append(f"<div class='a h' style='left:{L}px;top:{y}px;{art_shadow()}'>{E(heading)}</div>"); y+=D["heading_to_art"]
    def caption(i):
        text = E(items[i % len(items)]["title"])
        if numbered:
            return f"<b style=color:{QUATERNARY}>{i+1}</b>&nbsp; {text}"
        if remaining and i == 0:
            return f"{text} <span style=color:{QUATERNARY}>· {E(remaining)}</span>"
        return text

    row=o; o=[]
    slots=range(-1 if PEEK and scroll else 0, n+1 if PEEK and len(items)>n+scroll else n)  # the next card sits in its slot past the content edge
    for j in slots:
        i=j+scroll; x=xs[0]+j*stride; im=items[i % len(items)].get("image")
        o.append(f"{artwork(im, f"left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{RAD if kind!='poster' else POSTER_RAD}px;object-fit:cover", f"a{' ring' if focus==j else ''}")}")
        if kind=='poster' and BADGES!='none' and (BADGES=='all' or focus==j):
            top,bot=PB[i%len(PB)]; top=list(map(E, top)); bot=E(bot); ch=6*u; fs=BADGE_FS; ins=2*u
            if FLOOR: fs=TXT['cap'][0]; ch=7*u           # readability floor: badge text never below the caption token (5u)
            if BSTYLE=='pill':                  # the server's card-overlays look, drawn as ui-spec §2.3 rule 5 says
                badges(o, x, y, w, h, top, bot)
                continue_badges=True
            elif BSTYLE=='minimal' and not FLOOR:  # bare text with only a soft shadow
                sh="text-shadow:0 1px 2px rgba(0,0,0,.6);font-size:%spx;font-weight:800;letter-spacing:.5px;color:#fff;line-height:%spx"%(fs,ch)
                o.append(f"<div class=a style='left:{x+ins}px;top:{y+ins}px;display:flex;gap:{3*u}px;{sh}'>{''.join(f'<span>{t}</span>' for t in top)}</div>")
                if bot: o.append(f"<div class=a style='left:{x+ins}px;top:{y+h-ins-ch}px;{sh}'>{bot}</div>")
                continue_badges=True
            elif BSTYLE in ('band','minimal'):   # minimal under the floor gets the band's scrim: contrast floor                  # Silo "Edge band": bare text in one strip per edge over a scrim that fades into the poster
                sh="text-shadow:0 1px 3px rgba(0,0,0,.75);font-size:%spx;font-weight:800;letter-spacing:.5px;color:#fff;line-height:%spx"%(fs,ch)
                ground = COLORS["badge_ground"]
                start, middle, end = (rgba(ground["color"], opacity) for opacity in ground["alphas"])
                sc=lambda d: f"linear-gradient({d},{start} 0,{middle} 55%,{end} 100%)"
                bh=ins+ch+3*ins
                o.append(f"<div class=a style='left:{x}px;top:{y}px;width:{w}px;height:{bh}px;border-radius:{POSTER_RAD}px {3*u}px 0 0;background:{sc('180deg')}'><div style='position:absolute;left:{ins}px;top:{ins}px;display:flex;gap:{3*u}px;{sh}'>{''.join(f'<span>{t}</span>' for t in top)}</div></div>")
                if bot: o.append(f"<div class=a style='left:{x}px;top:{y+h-bh}px;width:{w}px;height:{bh}px;border-radius:0 0 {3*u}px {3*u}px;background:{sc('0deg')}'><div style='position:absolute;left:{ins}px;bottom:{ins}px;{sh}'>{bot}</div></div>")
                continue_badges=True
            else: continue_badges=False
            chip=lambda t: f"<div style='height:{ch}px;line-height:{ch}px;padding:0 {1.5*u}px;border-radius:{1.5*u}px;background:rgba(20,22,26,.78);font-size:{fs}px;font-weight:700;letter-spacing:.3px'>{t}</div>"
            if not continue_badges:
                o.append(f"<div class=a style='left:{x+ins}px;top:{y+ins}px;display:flex;flex-direction:column;gap:{u}px;align-items:flex-start'>{''.join(chip(t) for t in top)}</div>")
                if bot: o.append(f"<div class=a style='left:{x+ins}px;top:{y+h-ins-ch}px'>{chip(bot)}</div>")
        if prog and prog[i%len(prog)]: o.append(f"<div class=a style='left:{x+G_M}px;top:{y+h-G_M}px;width:{w-2*G_M}px;height:{float(TOK["card_progress_height"])}px;border-radius:{u}px;background:rgba(255,255,255,.3)'><div style='width:{prog[i%len(prog)]*100:.0f}%;height:100%;background:#fff;border-radius:{u}px'></div></div>")
        if i in checks: o.append(f"<div class=a style='left:{x+w-G_M-TOK["watch_badge_size"]}px;top:{y+G_M}px;width:{float(TOK["watch_badge_size"])}px;height:{float(TOK["watch_badge_size"])}px;border-radius:50%;background:rgba(0,0,0,.6);display:flex;align-items:center;justify-content:center'>{ico('check',float(P["card_progress"]["check_size"]))}</div>")
        t=caption(i)
        o.append(f"<div class='a t' style='left:{x}px;top:{y+h+G_S}px;width:{w}px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;{'' if focus==j else f"color:{TERTIARY}"}'>{t}</div>")
    masked(row, o, row_mask())
    return y+h+G_S+TXT['body'][1]
def guides(o):
    o.append(f"<div class=a style='left:{SL}px;top:{T}px;width:{SR-SL}px;height:{B-T}px;outline:{max(1,u/2)}px dashed rgba(255,70,70,.9)'></div>")
    o.append(f"<div class=a style='left:{L}px;top:0;width:{R-L}px;height:{H}px;border-left:{max(1,u/2)}px dotted rgba(80,200,255,.9);border-right:{max(1,u/2)}px dotted rgba(80,200,255,.9)'></div>")
    o.append(f"<div class=a style='left:0;top:{LINE}px;width:{W}px;border-top:{max(1,u/2)}px dotted rgba(80,200,255,.9)'></div>")
    o.append(f"<div class=a style='left:0;top:{IB['logo'][0]}px;width:{W}px;border-top:{max(1,u/2)}px dotted rgba(255,210,80,.8)'></div>")
LOREM = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Integer vel nunc sed arcu laoreet tincidunt."
MOVIE = sample("movie", {
    "title": "Title 1", "meta": ["2024", "1 h 40 min", "PG", "Adventure", "★ 7.0"],
    "synopsis": LOREM, "credits": "Director 1", "details": ["Stereo", "Subtitles off", "HD"],
    "tagline": "Lorem ipsum dolor sit amet.", "remaining": "54 min left",
})
SERIES = sample("series", {
    "title": "Title 2", "meta": ["2022", "3 Seasons", "TV-MA", "Drama", "★ 8.2"],
    "synopsis": LOREM, "credits": "Cast 1, Cast 2", "details": ["Stereo", "Subtitles off", "HD"],
})
POST = sample_cards("posters", 10)
CW = sample_cards("continue_watching", 6)
EPISODES = sample_cards("episodes", 5)
CAST = sample("cast", [{"name": f"Cast {i+1}", "role": f"Role {i+1}"} for i in range(9)])
PB = sample("badges", [(["1080P", "EAC3"], ""), (["1080P"], "BLURAY"), (["4K", "AC3"], "BLURAY")])


def home(g):
    o=[]; backdrop(o,MOVIE); topbar(o,'Home')
    if BAND=='buttons':
        info(o,MOVIE,[('p','Resume','play',MOVIE["remaining"],.10),('','More info','more',None,0)])
    elif BAND=='drop':
        global IB
        keep=IB; d=BTN_H+G_M; IB={k:(a+d,b+d) for k,(a,b) in keep.items()}; info(o,MOVIE); IB=keep
    else:
        info(o,MOVIE)
    cards(o,'land','Continue Watching',CW,LINE,focus=0,prog=[.10,.14,.47,.17,.11,.24],remaining=MOVIE["remaining"])
    if g: guides(o)
    return o
def library(g):
    o=[]; backdrop(o,MOVIE); topbar(o,'Movies'); info(o,MOVIE)
    cards(o,'poster',sample("poster_heading", "Featured Titles"),POST,LINE,focus=0)
    if g: guides(o)
    return o
def library_scrolled(g):
    # One pitch past the last slot: focus on the last slot, the card before the first slot fades in the left margin.
    o=[]; backdrop(o,MOVIE); topbar(o,'Movies'); info(o,MOVIE)
    n,_,_=fit('poster')
    cards(o,'poster',sample("poster_heading", "Featured Titles"),POST,LINE,focus=n-1,scroll=1)
    if g: guides(o)
    return o
def movie(g):
    o=[]; backdrop(o,MOVIE); backbar(o); info(o,MOVIE,[('p','Resume','play',MOVIE["remaining"],.46),('','','restart',None,0),('','','trailer',None,0),('','','plus',None,0),('','','more',None,0)],focus=0)  # B.1 Action row: only the focused secondary action is labelled
    n,w,xs=fit('cast'); p=height('cast'); y=LINE
    o.append(f"<div class='a h' style='left:{L}px;top:{y}px'>Cast &amp; Crew<span style='margin-left:{G_S}px;font-size:{TXT['body'][0]}px;font-weight:500;color:{TERTIARY}'>24</span></div>"); y+=D["heading_to_art"]
    row=[]
    for i in range(n+1 if PEEK else n):        # the next cast card sits in its slot past the content edge
        x=xs[0]+i*pitch("cast"); c=CAST[i%len(CAST)]
        row.append(f"{artwork(c.get("image"), f"left:{x+D["art"]["cast_left_offset"]}px;top:{y}px;width:{p}px;height:{p}px;border-radius:50%;object-fit:cover;object-position:center", "a")}")
        row.append(f"<div class='a t' style='left:{x}px;top:{y+p+G_S}px;width:{w}px;text-align:center;white-space:nowrap;overflow:hidden;text-overflow:ellipsis'>{E(c["name"])}</div><div class='a cap' style='left:{x}px;top:{y+p+G_S+TXT['body'][1]}px;width:{w}px;text-align:center'>{E(c["role"])}</div>")
    masked(o, row, row_mask())
    if g: guides(o)
    return o
def series(g):
    o=[]; backdrop(o,SERIES); backbar(o); info(o,SERIES,[('p','Resume S3:E2','play',None,.35),('','','trailer',None,0),('','','plus',None,0),('','','more',None,0)])
    # B.4 Season tabs: a started season shades its unwatched share (black 45 % over the pill fill); the count shows only on the focused tab.
    watched=[1,1,.4]
    def shade(i):
        w=watched[i]
        if not 0<w<1: return ""
        fill=PILL_SELECTED_FILL if i==2 else PILL_FILL
        return f"background:linear-gradient(to right,transparent {w*100:g}%,rgba(0,0,0,.45) {w*100:g}%),{fill};"
    tabs="".join(f"<div class=t style='height:{TAB_H}px;line-height:{TAB_H}px;padding:0 {G_M}px;border-radius:{TAB_H/2}px;{pill_style(i==2)}{shade(i)}'>Season {i+1}</div>" for i in range(3))
    o.append(f"<div class=row style='left:{L}px;top:{LINE}px'>{tabs}</div>")
    cards(o,'land',None,EPISODES,LINE+TAB_H+G_M,focus=1,prog=[0,.35,0,0],checks=(0,),numbered=True)
    if g: guides(o)
    return o
def main():
    pages={'home':home,'library':library,'library-scrolled':library_scrolled,'movie':movie,'series':series}
    for p,fn in pages.items():
        for g in (False,True):
            open(f"{name}-{p}{'-g' if g else ''}{('-'+MODE) if PEEK else ''}{TAG}.html",'w').write(f"<html><head><meta charset=utf-8><style>{css()}</style></head><body><div id=c>{''.join(fn(g))}</div></body></html>")
    if name=='roku':                          # Roku authors FHD and scales to HD by 2/3: every position must be a multiple of 3
        vals={'L':L,'R':R,'line':LINE,'backdrop_left':BACKDROP_LEFT,'backdrop_width':BACKDROP_WIDTH,'backdrop_bottom':BACKDROP_BOTTOM,**{k+str(i):v for k,t in IB.items() for i,v in enumerate(t)},
              **{f'fade_{a}_{e}{i}':v for a,d in edge_fade().items() for e,pair in d.items() for i,v in enumerate(pair)}}
        for k in SLOT_KINDS:
            n,w,xs=fit(k); vals[k+'_w']=w; vals[k+'_h']=height(k); vals.update({f'{k}_x{i}':x for i,x in enumerate(xs)})
        bad={k:v for k,v in vals.items() if abs(v/3-round(v/3))>1e-9}
        print('roku HD whole-pixel check:', 'all multiples of 3' if not bad else bad)
    print(json.dumps({'platform':name,'u':u,'content':[L,R],'line':LINE,'backdrop':[BACKDROP_LEFT,BACKDROP_WIDTH,BACKDROP_BOTTOM],'rows':rows(),'info':IB,'counts':{k:fit(k)[:2] for k in SLOT_KINDS if k != 'calendar'},'edge_fade':edge_fade()}))


if __name__ == "__main__":
    main()
