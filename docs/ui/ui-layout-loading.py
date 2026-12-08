# Loading sheet (ui-components.md B.4 "Loading", draft 12-07): page skeletons, the player's start screen, the app
# start screen and the bale mark in its places. Run like the other generators:
#   uv run python -I docs/ui/ui-layout-loading.py xbox [peek]
# Writes x-loading-<state>.html to the current directory. The pages animate; screenshots catch one moment.
from importlib import import_module
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
C = import_module("ui-layout-gen")
PG = import_module("ui-layout-pages")
A = C.ACC
u, E, fl = C.u, C.E, C.fl

# Draft values (ui-components.md B.4 Loading). Sizes in u; times in ms.
MARK_ZONE = 20*u          # page, zone and player sizes = button height
MARK_INLINE = 8*u         # inside a button or a row end
SKELETON = C.REST_FILL    # placeholder fill = the card rest fill, as the card loading state
SWEEP = "rgba(255,255,255,.07)"
SWEEP_MS, MARK_MS, MARK_STEP_MS = 1600, 1500, 180


def anim_css():
    # One light across the screen: each placeholder offsets the gradient by its own left edge (--x).
    return (f"@keyframes sweep{{0%{{background-position:calc({C.W}px - var(--x)) 0}}100%{{background-position:calc(-{C.W/2}px - var(--x)) 0}}}}"
            f".sk{{position:absolute;--x:0px;background-color:{SKELETON};background-image:linear-gradient(90deg,rgba(255,255,255,0) 0,{SWEEP} 50%,rgba(255,255,255,0) 100%);"
            f"background-size:{C.W/2}px 100%;background-repeat:no-repeat;animation:sweep {SWEEP_MS}ms linear infinite}}"
            f"@keyframes band{{0%{{transform:scaleX(0);opacity:1}}45%{{transform:scaleX(1);opacity:1}}80%,100%{{transform:scaleX(1);opacity:0}}}}"
            f".band{{display:block;border-radius:999px;background:{A['mark']};transform-origin:left;animation:band {MARK_MS}ms ease-in-out infinite}}"
            f"@keyframes bar{{0%{{left:-30%}}100%{{left:100%}}}}")


def mark(size, x=None, y=None, centre=None, outline="rgba(255,255,255,.35)", band_color=None, backing=None):
    """The bale mark: a rounded square (card corner proportion) whose three bands fill in turn, then fade together."""
    line = max(u/2, fl(size/20)) if size < 12*u else u
    band = max(u/2, size/9)
    pad = size*0.2
    if centre: x, y = centre[0] - size/2, centre[1] - size/2
    colour = f"background:{band_color};" if band_color else ""
    bands = "".join(f"<i class=band style='height:{band}px;{colour}animation-delay:{i*MARK_STEP_MS}ms'></i>" for i in range(3))
    back = f"background:{backing};" if backing else ""
    return (f"<div class=a style='left:{x}px;top:{y}px;width:{size}px;height:{size}px;box-sizing:border-box;border:{line}px solid {outline};"
            f"border-radius:{size*0.24}px;{back}display:flex;flex-direction:column;justify-content:space-evenly;padding:0 {pad}px'>{bands}</div>")


def sk(o, x, y, w, h, r=None):
    o.append(f"<div class=sk style='--x:{x}px;left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{C.TXT['body'][0]/2 if r is None else r}px'></div>")


def text_line(o, x, top, w, kind="body"):
    size, line = C.TXT[kind]
    sk(o, x, top + (line - size)/2, w, size)


def info_skeleton(o, buttons):
    top, bottom = C.IB["logo"]
    lw = float(C.P["info"]["logo_max_width"])
    sk(o, C.L, bottom - fl(0.55*(bottom - top)), fl(0.7*lw), fl(0.55*(bottom - top)), 3*u)
    text_line(o, C.L, C.IB["meta"][0], fl(0.45*lw))
    sw = float(C.P["info"]["synopsis_width"])
    for i in range(C.SYN):
        text_line(o, C.L, C.IB["syn"][0] + i*C.TXT["body"][1], sw if i < C.SYN - 1 else fl(0.6*sw))
    text_line(o, C.L, C.IB["details"][0], fl(0.55*lw))
    if buttons:
        x = C.L
        for w in buttons:
            sk(o, x, C.IB["buttons"][0], w, C.BTN_H, C.BTN_H/2); x += w + C.G_S


def heading_line(o, y, w):
    size, line = C.TXT["head"]
    sk(o, C.L, y + (line - size)/2, w, size)


def row_skeleton(o, kind, y, heading=True):
    n, w, xs = C.fit(kind); h = C.height(kind)
    if heading: heading_line(o, y, 64*u); y += C.D["heading_to_art"]
    parts = []
    for j in range(n + (1 if C.PEEK else 0)):
        x = xs[0] + j*C.pitch(kind)
        parts.append(f"<div class=sk style='--x:{x}px;left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{C.POSTER_RAD if kind == 'poster' else C.RAD}px'></div>")
    C.masked(o, parts, C.row_mask())


def home():
    o = []; C.topbar(o, 'Home')
    info_skeleton(o, [48*u, 48*u])
    row_skeleton(o, 'land', C.LINE)
    return o


def detail():
    o = []; C.backbar(o)
    info_skeleton(o, [56*u] + [C.BTN_H]*4)
    n, w, xs = C.fit('cast'); p = C.height('cast'); y = C.LINE
    heading_line(o, y, 56*u); y += C.D["heading_to_art"]
    parts = []
    for i in range(n + (1 if C.PEEK else 0)):
        x = xs[0] + i*C.pitch("cast")
        parts.append(f"<div class=sk style='--x:{x + C.D['art']['cast_left_offset']}px;left:{x + C.D['art']['cast_left_offset']}px;top:{y}px;width:{p}px;height:{p}px;border-radius:50%'></div>")
        size, line = C.TXT["body"]
        parts.append(f"<div class=sk style='--x:{x + w*0.2}px;left:{x + w*0.2}px;top:{y + p + C.G_S + (line - size)/2}px;width:{w*0.6}px;height:{size}px;border-radius:{size/2}px'></div>")
    C.masked(o, parts, C.row_mask())
    return o


def grid():
    o = []; C.topbar(o, 'Movies')
    ty = C.P["search"]["header_top"]
    size, line = C.text("page_title")
    sk(o, C.L, ty + (line - size)/2, 60*u, size, size/2)
    y = ty + line + C.G_L
    n, w, xs = C.fit("poster"); h = C.height("poster")
    for r in range(3):
        for j in range(n):
            sk(o, xs[j], y, w, h, C.POSTER_RAD)
        y += h + C.G_S + C.TXT["body"][1] + C.G_L
    return o


def player():
    o = []
    item = C.MOVIE
    o.append(C.artwork(item.get("backdrop"), f"left:0;top:0;width:{C.W}px;height:{C.H}px;object-fit:cover;filter:blur({4*u}px);transform:scale(1.04)", "a"))
    o.append(f"<div class=a style='inset:0;background:linear-gradient(0deg,rgba(0,0,0,.85) 0,rgba(0,0,0,.55) 45%,rgba(0,0,0,.45) 100%)'></div>")
    lw = float(C.P["info"]["logo_max_width"])
    bar_y = C.B - 2*u
    status_top = bar_y - C.G_L - C.TXT["body"][1]
    logo_bottom = status_top - C.G_M
    logo_h = 40*u
    image = item.get("logo")
    size = f"max-width:{lw}px" if image else f"width:{lw}px;font-size:{12*u}px;font-weight:700;display:flex;align-items:flex-end"
    o.append(C.artwork(image, f"left:{C.L}px;top:{logo_bottom - logo_h}px;{size};height:{logo_h}px;object-fit:contain;object-position:left bottom", "a", item["title"]))
    o.append(f"<div class='a t' style='left:{C.L}px;top:{status_top}px;color:{C.SECONDARY}'>Resuming at 14:20</div>")
    o.append(f"<div class=a style='left:{C.L}px;top:{bar_y}px;width:{C.R - C.L}px;height:{2*u}px;border-radius:{u}px;background:rgba(255,255,255,.2);overflow:hidden'>"
             f"<div class=a style='top:0;bottom:0;width:30%;border-radius:{u}px;background:#EDEDED;animation:bar 1400ms ease-in-out infinite'></div></div>")
    return o


def start():
    o = []
    cx, cy = C.W/2, C.H/2
    o.append(f"<div class=a style='left:0;top:{cy - 8*u}px;width:{C.W}px;text-align:center;font-size:{12*u}px;line-height:{16*u}px;font-weight:700;letter-spacing:{6*u}px;padding-left:{6*u}px'>BALE</div>")
    o.append(f"<div class=a style='left:{cx - 24*u}px;top:{cy + 16*u}px;width:{48*u}px;height:{u}px;border-radius:{u}px;background:rgba(255,255,255,.12);overflow:hidden'>"
             f"<div class=a style='top:0;bottom:0;width:40%;background:{A['mark']};animation:bar 1400ms ease-in-out infinite'></div></div>")
    return o


def marks():
    """The mark in its places: grid load-more, a Request button, a section of Detail, mid-play buffering."""
    o = []; C.topbar(o, 'Movies')
    lab = lambda x, y, t: o.append(f"<div class='a cap' style='left:{x}px;top:{y}px;color:{C.QUATERNARY}'>{E(t)}</div>")
    col = C.fl((C.R - C.L - C.G_L)/2)
    x1, x2 = C.L, C.L + col + C.G_L
    y = C.T + C.BAR_H + 2*C.G_L
    # 1 grid: last row + load-more mark centred under it
    lab(x1, y, "Grid: more pages loading (zone size)")
    n, w, xs = C.fit("poster"); h = fl(C.height("poster")*0.5)
    yy = y + C.TXT["cap"][1] + C.G_S
    k = 4
    for j in range(k):
        cx = x1 + j*(fl((col - (k-1)*C.G_M)/k) + C.G_M)
        o.append(C.artwork(C.POST[j].get("image") if C.POST else None, f"left:{cx}px;top:{yy}px;width:{fl((col - (k-1)*C.G_M)/k)}px;height:{h}px;border-radius:{C.POSTER_RAD}px;object-fit:cover;object-position:top", "a"))
    o.append(mark(MARK_ZONE, centre=(x1 + col/2, yy + h + C.G_L + MARK_ZONE/2)))
    # 2 request button (inline)
    lab(x2, y, "Button: request being sent (inline size, ink colours)")
    by = y + C.TXT["cap"][1] + C.G_S
    bw = 64*u
    o.append(f"<div class=a style='left:{x2}px;top:{by}px;width:{bw}px;height:{C.BTN_H}px;border-radius:{C.BTN_H/2}px;background:{C.FOCUSED_FILL};display:flex;align-items:center;justify-content:center;gap:{C.G_S}px;color:{C.INK};font-size:{C.TXT['body'][0]}px;font-weight:600'>"
             f"<span style='position:relative;width:{MARK_INLINE}px;height:{MARK_INLINE}px'>{mark(MARK_INLINE, 0, 0, outline='rgba(0,0,0,.45)', band_color=C.INK)}</span>Requesting</div>")
    o.append(f"<div class=a style='left:{x2 + bw + C.G_S}px;top:{by}px;width:{C.BTN_H}px;height:{C.BTN_H}px;border-radius:50%;background:{C.REST_FILL}'>{mark(MARK_INLINE, (C.BTN_H - MARK_INLINE)/2, (C.BTN_H - MARK_INLINE)/2)}</div>")
    lab(x2 + bw + C.G_S + C.BTN_H + C.G_S, by + (C.BTN_H - C.TXT['cap'][1])/2, "icon button (rest)")
    # 3 detail section loading
    sy = by + C.BTN_H + 2*C.G_L
    lab(x2, sy, "Section still loading (Person works, episodes)")
    o.append(f"<div class='a h' style='left:{x2}px;top:{sy + C.TXT['cap'][1] + C.G_S}px'>Known for</div>")
    mark_y = sy + C.TXT['cap'][1] + C.G_S + C.TXT['head'][1] + C.G_M
    o.append(mark(MARK_ZONE, x2, mark_y))
    # 4 player buffering
    py = yy + h + 2*C.G_L + MARK_ZONE + C.G_L
    lab(x1, py, "Player buffering: see x-loading-use-player (bar on the timeline, owner 12-07)")
    ph = C.B - py - C.TXT["cap"][1] - C.G_S
    pw = fl(ph*16/9)
    tile_y = py + C.TXT["cap"][1] + C.G_S
    o.append(C.artwork(C.MOVIE.get("backdrop"), f"left:{x1}px;top:{tile_y}px;width:{pw}px;height:{ph}px;border-radius:{C.RAD}px;object-fit:cover;filter:brightness(.7)", "a"))
    o.append(mark(MARK_ZONE, centre=(x1 + pw/2, tile_y + ph/2), outline="rgba(237,237,237,.6)", backing="rgba(0,0,0,.45)"))
    # 5 sizes
    zy = mark_y + MARK_ZONE + 2*C.G_L
    lab(x2, zy, "Sizes: zone 20u, inline 8u")
    o.append(mark(MARK_ZONE, x2, zy + C.TXT['cap'][1] + C.G_S))
    o.append(mark(MARK_INLINE, x2 + MARK_ZONE + C.G_L, zy + C.TXT['cap'][1] + C.G_S + (MARK_ZONE - MARK_INLINE)/2))
    return o


# ---------- The mark where it would be used (one page each) ----------
def use_player():
    # Player buffering (owner 12-07, option B): the start screen's bar on the timeline's line, over a bottom shade.
    o = []
    o.append(C.artwork(C.MOVIE.get("backdrop"), f"left:0;top:0;width:{C.W}px;height:{C.H}px;object-fit:cover", "a"))
    bar_y = C.B - 2*u
    o.append(f"<div class=a style='left:0;top:{bar_y - 30*u}px;width:{C.W}px;height:{C.H - bar_y + 30*u}px;background:linear-gradient(0deg,rgba(0,0,0,.55),rgba(0,0,0,0))'></div>")
    o.append(f"<div class=a style='left:{C.L}px;top:{bar_y}px;width:{C.R - C.L}px;height:{2*u}px;border-radius:{u}px;background:rgba(255,255,255,.2);overflow:hidden'>"
             f"<div class=a style='top:0;bottom:0;width:30%;border-radius:{u}px;background:#EDEDED;animation:bar 1400ms ease-in-out infinite'></div></div>")
    return o


def use_grid_more():
    o = []; C.topbar(o, 'Movies')
    n, w, xs = C.fit("poster"); h = C.height("poster")
    pitch = h + C.G_S + C.TXT["body"][1] + C.G_L
    top = C.B - 2*pitch + C.G_L
    rows = []
    for r in range(-1, 2):
        y = top + r*pitch
        for c in range(n):
            if r == 1: continue
            item = PG.GRID[(r + 1)*n + c]
            rows.append(C.artwork(item.get("image"), f"left:{xs[c]}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{C.POSTER_RAD}px;object-fit:cover", "a ring" if (r, c) == (0, 3) else "a"))
            rows.append(f"<div class='a t' style='left:{xs[c]}px;top:{y+h+C.G_S}px;width:{w}px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;{'' if (r, c) == (0, 3) else f'color:{C.TERTIARY}'}'>{E(item['title'])}</div>")
    C.masked(o, rows, C.grid_mask(C.T + C.BAR_H, C.T + C.BAR_H + C.G_L))
    next_top = top + pitch
    o.append(mark(MARK_ZONE, centre=(C.W/2, min(next_top + h/2, (next_top + C.B)/2 + MARK_ZONE/2))))
    return o


def use_person_works():
    o = []; PG.person_head(o)
    o.append(f"<div class='a t' style='left:{C.L}px;top:{C.IB['details'][0]}px;color:{C.QUATERNARY}'>Actor &nbsp;·&nbsp; 14 titles in your library</div>")
    o.append(f"<div class='a h' style='left:{C.L}px;top:{C.LINE}px'>In Your Library</div>")
    row_skeleton(o, 'poster', C.LINE + C.D["heading_to_art"], heading=False)   # works: real heading, skeleton posters
    return o


def use_request():
    o = []; C.backdrop(o, C.MOVIE); C.backbar(o)
    C.info(o, C.MOVIE)
    y = C.IB["buttons"][0]; bw = 72*u
    o.append(f"<div class='a ring' style='left:{C.L}px;top:{y}px;width:{bw}px;height:{C.BTN_H}px;border-radius:{C.BTN_H/2}px;background:{C.FOCUSED_FILL};display:flex;align-items:center;justify-content:center;gap:{C.G_S}px;color:{C.INK};font-size:{C.TXT['body'][0]}px;font-weight:600'>"
             f"<span style='position:relative;width:{MARK_INLINE}px;height:{MARK_INLINE}px'>{mark(MARK_INLINE, 0, 0, outline='rgba(0,0,0,.45)', band_color=C.INK)}</span>Requesting</div>")
    o.append(f"<div class=a style='left:{C.L + bw + C.G_S}px;top:{y}px;width:{C.BTN_H}px;height:{C.BTN_H}px;border-radius:50%;background:{C.REST_FILL}'>{mark(MARK_INLINE, (C.BTN_H - MARK_INLINE)/2, (C.BTN_H - MARK_INLINE)/2)}</div>")
    o.append(f"<div class='a cap' style='left:{C.L}px;top:{y + C.BTN_H + C.G_S}px;color:{C.QUATERNARY}'>Left: request being sent (focused). Right: Follow being saved (at rest).</div>")
    return o


def use_signin():
    o = []
    o.append(f"<div class=a style='inset:0;background:radial-gradient(120% 90% at 30% 20%,{A['backdrop']} 0,rgba(12,13,16,0) 70%)'></div>")
    title_size, title_line = C.text("page_title")
    x = C.L + 40*u; y = C.H/2 - 60*u
    o.append(f"<div class=a style='left:{x}px;top:{y}px;font-size:{title_size}px;line-height:{title_line}px;font-weight:700'>Sign in to Silo</div>")
    steps = ["Scan the code with your phone", "or go to your server and enter", "the code shown below"]
    for i, t in enumerate(steps):
        o.append(f"<div class='a t' style='left:{x}px;top:{y + title_line + C.G_M + i*C.TXT['body'][1]}px;color:{C.SECONDARY}'>{t}</div>")
    o.append(f"<div class=a style='left:{x}px;top:{y + title_line + C.G_M + 3*C.TXT['body'][1] + C.G_M}px;font-size:{10*u}px;font-weight:700;letter-spacing:{2*u}px'>K7Q-2XM</div>")
    qs = 100*u; qx = C.R - 40*u - qs; qy = C.H/2 - qs/2 - 10*u
    o.append(f"<div class=a style='left:{qx}px;top:{qy}px;width:{qs}px;height:{qs}px;border-radius:{C.TOK['radius']['panel']}px;background:#fff'>{mark(MARK_ZONE, (qs - MARK_ZONE)/2, (qs - MARK_ZONE)/2, outline='rgba(17,17,17,.45)', band_color='#111')}</div>")
    o.append(f"<div class='a cap' style='left:{qx}px;top:{qy + qs + C.G_S}px;width:{qs}px;text-align:center;color:{C.QUATERNARY}'>QR code being fetched</div>")
    sy = qy + qs + C.G_L + C.G_M
    o.append(f"<div class=a style='left:{qx}px;top:{sy}px;width:{qs}px;display:flex;align-items:center;justify-content:center;gap:{C.G_S}px'>"
             f"<span style='position:relative;width:{MARK_INLINE}px;height:{MARK_INLINE}px'>{mark(MARK_INLINE, 0, 0)}</span><span class=t style='color:{C.SECONDARY}'>Waiting for approval</span></div>")
    return o


def main():
    pages = {"home": home, "detail": detail, "grid": grid, "player": player, "start": start, "marks": marks,
             "use-player": use_player, "use-grid-more": use_grid_more, "use-person-works": use_person_works,
             "use-request": use_request, "use-signin": use_signin}
    for name, fn in pages.items():
        Path(f"x-loading-{name}.html").write_text(
            f"<html><head><meta charset=utf-8><style>{C.css()}{anim_css()}</style></head><body><div id=c>{''.join(fn())}</div></body></html>",
            encoding="utf-8")
        print(f"x-loading-{name}.html")


if __name__ == "__main__":
    main()
