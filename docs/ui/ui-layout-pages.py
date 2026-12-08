# /// script
# dependencies = ["babel"]
# ///
from datetime import date, time, timedelta
import re

from babel import Locale
from babel.dates import format_date, format_skeleton, format_time

from importlib import import_module
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
C = import_module("ui-layout-gen")

# Calendar, Search, grids, Person and Settings use the shared TV layout tokens.
GRID = C.sample_cards("grid", 20)
PERSON = C.sample("person", {
    "name": "Person 1",
    "birth": "Born 1970",
    "bio": C.LOREM,
    "library": [(None, "Title 1", "center"), (None, "Title 2", "center")],
    "filmography": [(f"Title {i+1}", "2024", None, "center") for i in range(9)],
})
TITLE = C.text("page_title")
HDR_TOP = C.P["search"]["header_top"]
BACK_FOCUS = bool(__import__("os").environ.get("BACK_FOCUS"))
def page(body,name):
    open(name+'.html','w').write(f"<html><head><meta charset=utf-8><style>{C.css()}</style></head><body><div id=c style='background:{C.PAGE_BG}'>{body}</div></body></html>")
def title(o,t,sub=None,y=HDR_TOP):
    o.append(f"<div class=a style='left:{C.L}px;top:{y}px;height:{TITLE[1]}px;line-height:{TITLE[1]}px;font-size:{TITLE[0]}px;font-weight:700'>{C.E(t)}{f'<span class=t style=margin-left:{C.G_M}px;color:{C.QUATERNARY};font-weight:500>{C.E(sub)}</span>' if sub else ''}</div>")
def pills(o,items,sel,y,x=None,right=False,chosen=-1):
    # sel = focused and selected; chosen = selected or active without focus (B.4 Pills)
    y=y+(TITLE[1]-C.TAB_H)/2 if y==HDR_TOP else y
    look=lambda i: C.pill_style(i in (sel, chosen), i==sel)
    p="".join(f"<div class=t style='height:{C.TAB_H}px;line-height:{C.TAB_H}px;padding:0 {C.G_M}px;border-radius:{C.TAB_H/2}px;{look(i)}'>{C.E(t)}</div>" for i,t in enumerate(items))
    pos=f"right:{C.W-C.R}px" if right else f"left:{x if x is not None else C.L}px"
    o.append(f"<div class=row style='{pos};top:{y}px'>{p}</div>")
# Grid pages (ui-spec B.2, owner 12-04 option G1): the header's title line ends on the landing's logo-slot bottom;
# row 1's art starts one L gap below it, row 2's art top sits on the landing row's art top, and the row gap derives
# from those two lines. Rows rest on the same two lines; the next row starts in the bottom margin under the fade.
GRID_SHIFT = C.IB["logo"][1] - C.P["grid"]["title"]["bottom"]
GRID_HDR = C.P["grid"]["title"]["top"] + GRID_SHIFT
GRID_ROW1 = C.P["grid"]["first_art_top"] + GRID_SHIFT
GRID_ROW2 = C.P["grid"]["second_art_top"] + C.LINE - C.D["first_row_line"]
def grid(o,items,rows=None,badges=True,focus=0,fade=True):
    n,w,xs=C.fit('poster'); h=C.height("poster")
    pitch=C.P["grid"]["pitch"] if not GRID_SHIFT and C.POSTER_OVERRIDE is None else GRID_ROW2-GRID_ROW1                      # art + S + caption line + derived gap
    g=o; o=[]
    for r in range(3):
        for c in range(n):
            i=r*n+c; x=xs[c]; y=GRID_ROW1+r*pitch
            o.append(f"{C.artwork(items[i%len(items)].get("image"), f"left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{C.POSTER_RAD}px;object-fit:cover", f"a{' ring' if i==focus else ''}")}")
            if badges:
                top_b,bot=C.PB[i%len(C.PB)]
                C.badges(o, x, y, w, h, [C.E(t) for t in top_b], C.E(bot))
            o.append(f"<div class='a t' style='left:{x}px;top:{y+h+C.G_S}px;width:{w}px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;{'' if i==focus else f"color:{C.TERTIARY}"}'>{C.E(items[i%len(items)]["title"])}</div>")
    C.masked(g, o, C.grid_mask(C.IB["logo"][1], GRID_ROW1) if fade else "")
    return GRID_ROW1,n,w
def empty_state(o,heading,hint):
    # Centred on the screen, not on the area under the header (owner 12-04).
    top = C.P["empty"]["top"]
    o.append(f"<div class=a style='left:0;width:{C.W}px;top:{float(top)}px;text-align:center'><div class=h>{C.E(heading)}</div><div class=cap style='margin-top:{C.G_S}px'>{C.E(hint)}</div></div>")
# ---------- Library browse (grid + A–Z rail) ----------
def library_grid(g=False):
    o=[]; C.topbar(o,'Movies'); title(o,'Movies','1,284 titles',y=GRID_HDR)
    pills(o,['Sort: Recently added','Genre: All','Jump to letter'],-1,GRID_HDR+(TITLE[1]-C.TAB_H)/2,right=True)
    grid(o,GRID)
    if g: C.guides(o)
    page("".join(o),'x-library-grid'+('-g' if g else ''))
# A–Z column (ui-spec B.2, owner 12-04 option A+D): fades in at the right edge over the grid. Sizes by distance from
# the highlight; entries stack without gaps, centred in the grid band; the chosen letter (current filter) is accent text, bold.
AZ_W = C.TOK["az_width"]
AZ = C.P["az_column"]
AZ_ROWS = [
    (C.TOK["az_highlight_text"], C.INK, AZ["highlight_weight"]),
    (C.TOK["az_adjacent_text"], C.WHITE, 500),
    (C.TOK["az_near_text"], C.SECONDARY, 500),
    (C.TOK["az_rest_text"], C.QUATERNARY, 500),
]


AZ_GLYPH = 'M3,3 H11 V11 H3 Z M13,3 H21 V11 H13 Z M3,13 H11 V21 H3 Z M13,13 H21 V21 H13 Z'  # the Browse row's mark
def az_column(o,highlight,chosen):
    entries=['All','#']+[chr(c) for c in range(65,91)]
    left = float(AZ["left"])
    scrim_start = float(AZ["scrim_start"])
    if C.POSTER_OVERRIDE is not None:
        n, _, xs = C.fit("poster")
        scrim_start = xs[max(0, n-2)]
    opacity = C.fill("scrim.az")
    o.append(f"<div class=a style='left:0;top:0;width:{C.W}px;height:{C.H}px;"
             f"background:linear-gradient(90deg,{C.FADE_CLEAR} {scrim_start}px,{opacity} {left}px,{opacity} {C.W}px)'></div>")
    k = entries.index(highlight)
    styles = [AZ_ROWS[min(abs(i-k),len(AZ_ROWS)-1)] for i in range(len(entries))]
    rows = [(style["size"], style["line"], color, weight) for style, color, weight in styles]
    y = AZ["tops"][k] if not GRID_SHIFT else C.fl(GRID_ROW1 + (C.B - GRID_ROW1 - sum(row[1] for row in rows))/2)
    for i,(e,(fs,lh,col,wt)) in enumerate(zip(entries,rows)):
        if i==k:
            o.append(f"<div class=a style='left:{left}px;top:{y}px;width:{AZ_W}px;height:{lh}px;border-radius:{C.TOK["az_chip_radius"]}px;background:{C.FOCUSED_FILL}'></div>")
        elif e==chosen: col=C.ACC['text']; wt=AZ["chosen_weight"]      # accent text (§2.2 Accent) plus weight: never colour alone
        if e=='All':                                   # the grid glyph (B.2.3), not the word
            box=round(fs*C.TOK["az_glyph_box"],2)
            o.append(f"<div class=a style='left:{left}px;top:{y}px;width:{AZ_W}px;height:{lh}px;display:flex;align-items:center;justify-content:center'>"
                     f"<svg viewBox='0 0 24 24' width='{box}' height='{box}' style='display:block'><path fill='{col}' d='{AZ_GLYPH}'/></svg></div>")
        else:
            o.append(f"<div class=a style='left:{left}px;top:{y}px;width:{AZ_W}px;height:{lh}px;line-height:{lh}px;font-size:{fs}px;font-weight:{wt};color:{col};text-align:center'>{C.E(e)}</div>")
        y+=lh
def library_az(g=False):
    o=[]
    grid(o,GRID,focus=-1)
    az_column(o,'M','C')
    C.topbar(o,'Movies')                           # the bar and the header stay above the scrim
    title(o,'Movies','1,284 titles',y=GRID_HDR)
    pills(o,['Sort: Recently added','Genre: All','Jump to letter'],-1,GRID_HDR+(TITLE[1]-C.TAB_H)/2,right=True,chosen=2)
    if g: C.guides(o)
    page("".join(o),'x-library-az'+('-g' if g else ''))
def favorites_empty():
    o=[]; C.topbar(o,'For You'); title(o,'Favorites',y=GRID_HDR)
    pills(o,['Movies','Series'],0,GRID_HDR+(TITLE[1]-C.TAB_H)/2,right=True)
    empty_state(o,'No favorite movies','Favorite a movie and it shows up here.')
    page("".join(o),'x-favorites-empty')
# ---------- Collection ----------
def collection():
    o=[]; C.backbar(o, focus=BACK_FOCUS); title(o,C.sample('collection_title', 'Collection 1'),'20 movies',y=GRID_HDR)
    pills(o,['Sort: Release date','Filter'],-1,GRID_HDR+(TITLE[1]-C.TAB_H)/2,right=True)
    grid(o,GRID[2:]+GRID[:2])
    page("".join(o),'x-collection')
def library_collections():
    # A library's Collections list (B.2 item 2, owner 12-07 option A): grid-page rules, title = library, count, no controls.
    o=[]; C.topbar(o,'Movies'); title(o,'Movies','84 collections',y=GRID_HDR)
    grid(o,GRID[4:]+GRID[:4],badges=False)
    page("".join(o),'x-collections')
SECTION_DIM = 0.35   # ui-tokens: grid section dim
def eyebrow(o, text, y, right=True, max_w=None):
    # ui-tokens Eyebrow: Inter regular, caption size, uppercase, tracking 0.26 em, text quaternary, one line.
    pos = f"right:{C.W-C.R}px" if right else f"left:{C.L}px"
    o.append(f"<div class=a style='{pos};top:{y}px;height:{TITLE[1]}px;line-height:{TITLE[1]}px;font-size:{C.TXT['cap'][0]}px;"
             f"letter-spacing:.26em;text-transform:uppercase;color:{C.QUATERNARY};white-space:nowrap;overflow:hidden;"
             f"text-overflow:ellipsis;{f'max-width:{max_w}px;' if max_w else ''}'>{C.E(text)}</div>")
def library_collections_shelves():
    # Collections with shelves (B.2 item 2, owner 12-08 render d): grid-page rules unchanged, each section starts a new
    # row, the focused card's shelf named on the title line, the other sections dimmed.
    names = C.sample('shelf_names', ['Shelf 1', 'Shelf 2'])
    sections = [(names[0], 3), (names[1], 6), (None, 20)]
    n, w, xs = C.fit('poster'); h = C.height('poster'); pitch = GRID_ROW2 - GRID_ROW1
    rows, k = [], 0
    for s, (_, count) in enumerate(sections):
        rows += [(s, list(range(k + r0, k + min(count, r0 + n)))) for r0 in range(0, count, n)]
        k += count
    focus_row = 1                                     # first row of the second shelf, resting on the second line
    items = GRID[4:] + GRID[:4]
    o = []; C.topbar(o, 'Movies'); title(o, 'Movies', '29 collections', y=GRID_HDR)
    eyebrow(o, sections[rows[focus_row][0]][0], GRID_HDR, max_w=C.fl((C.R - C.L) * 0.4))
    g = []
    for r, (sec, cells) in enumerate(rows[:3]):
        part = []
        for c, i in enumerate(cells):
            f = r == focus_row and c == 0; it = items[i % len(items)]; y = GRID_ROW1 + r * pitch
            part.append(C.artwork(it.get("image"), f"left:{xs[c]}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{C.POSTER_RAD}px;object-fit:cover", f"a{' ring' if f else ''}"))
            part.append(f"<div class='a t' style='left:{xs[c]}px;top:{y+h+C.G_S}px;width:{w}px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;{'' if f else f'color:{C.TERTIARY}'}'>{C.E(it['title'])}</div>")
        dim = '' if sec == rows[focus_row][0] else f'opacity:{SECTION_DIM};'
        g.append(f"<div class=a style='left:0;top:0;{dim}'>{''.join(part)}</div>")
    C.masked(o, g, C.grid_mask(C.IB["logo"][1], GRID_ROW1))
    page("".join(o), 'x-collections-shelves')
# ---------- Settings → Accounts (B.2 item 8, owner 12-07 option B: tvOS) ----------
def settings_accounts():
    o=[]; C.backbar(o); title(o,'Accounts',y=GRID_HDR)
    x=C.L; w=C.fl((C.R-C.L)*0.6); y=GRID_ROW1; capl=C.TXT['cap'][1]
    o.append(f"<div class='a cap' style='left:{x+8*C.u}px;top:{y}px;color:{C.TERTIARY};letter-spacing:.06em'>HOME SERVER</div>"); y+=capl+C.G_S
    rows=[("alex","2 profiles",True,False),("guest","Sign in again",True,False),("Add an account on Home server","",True,False),("Remove server","",False,True)]
    def row(y,l,v,chev,red,f):
        bg='#fff;color:#111' if f else 'rgba(255,255,255,.06)'
        col=(('color:#D22F3F;' if f else 'color:#FF6B78;') if red else '')
        ch="<span style='opacity:.6'>›</span>" if chev else ""
        o.append(f"<div class='a t{' ring' if f else ''}' style='left:{x}px;top:{y}px;width:{w}px;height:{C.BTN_H}px;padding:0 {8*C.u}px;border-radius:{C.BTN_H/2}px;display:flex;align-items:center;gap:{C.G_S}px;background:{bg};{col}'><span style='flex:1;font-weight:{600 if f else 500}'>{l}</span><span style='color:{'#555' if f else '#8a8e96'}'>{v}</span>{ch}</div>")
    for i,(l,v,ch,red) in enumerate(rows):
        row(y,l,v,ch,red,i==0); y+=C.BTN_H+C.G_S
    row(y+C.G_M,"Add a server","",True,False,False)
    o.append(f"<div class='a cap' style='left:{x}px;top:{C.B-2*capl}px;width:{w}px;color:{C.SECONDARY}'>Sign out of this account. It and its settings leave this Xbox; signing out of a server's only account removes the server too.</div>")
    page("".join(o),'x-accounts')
def settings_list_fade(header_bottom, first_top, footer_top, depth=None):
    # A scrolling Settings list between a fixed title and a fixed footer (§2.3 rule 4, lists, proposed 12-08). depth None:
    # the grid rule (clear at the title's bottom, opaque at the first row's line, mirrored above the footer). depth d:
    # a deeper fade, d past the clip line on each side, drawn only on a side with more rows beyond it.
    end = footer_top - C.G_S
    if depth is None:
        gap = first_top - header_bottom
        return (f"-webkit-mask-image:linear-gradient(180deg,{C.FADE_CLEAR} {header_bottom}px,{C.FADE_OPAQUE} {first_top}px,"
                f"{C.FADE_OPAQUE} {end-gap}px,{C.FADE_CLEAR} {end}px);")
    top = first_top - C.G_S
    return (f"-webkit-mask-image:linear-gradient(180deg,{C.FADE_CLEAR} {top}px,{C.FADE_OPAQUE} {top+depth}px,"
            f"{C.FADE_OPAQUE} {end-depth}px,{C.FADE_CLEAR} {end}px);")
def settings_accounts_scrolled(fade=True, depth=None, name=''):
    o=[]; C.backbar(o); title(o,'Accounts',y=GRID_HDR)
    x=C.L; w=C.fl((C.R-C.L)*0.6); capl=C.TXT['cap'][1]; pitch=C.BTN_H+C.G_S
    footer_top=C.B-2*capl; header_bottom=GRID_HDR+TITLE[1]
    def row(o2,y,l,v,chev,red,f):
        bg='#fff;color:#111' if f else 'rgba(255,255,255,.06)'
        col=(('color:#D22F3F;' if f else 'color:#FF6B78;') if red else '')
        ch="<span style='opacity:.6'>›</span>" if chev else ""
        o2.append(f"<div class='a t{' ring' if f else ''}' style='left:{x}px;top:{y}px;width:{w}px;height:{C.BTN_H}px;padding:0 {8*C.u}px;border-radius:{C.BTN_H/2}px;display:flex;align-items:center;gap:{C.G_S}px;background:{bg};{col}'><span style='flex:1;font-weight:{600 if f else 500}'>{l}</span><span style='color:{'#555' if f else '#8a8e96'}'>{v}</span>{ch}</div>")
    items=[("H","HOME SERVER"),("r","alex","2 profiles",True,False),("r","jamie","1 profile",True,False),("r","guest","Sign in again",True,False),
           ("r","Add an account on Home server","",True,False),("r","Remove server","",False,True),("H","CABIN"),
           ("r","alex","3 profiles",True,False),("r","Add an account on Cabin","",True,False),("r","Remove server","",False,True),("A",)]
    y=GRID_ROW1-1.6*pitch; inner=[]; focus_i=7
    for i,it in enumerate(items):
        if it[0]=="H":
            y+=C.G_M if i else 0
            inner.append(f"<div class='a cap' style='left:{x+8*C.u}px;top:{y}px;color:{C.TERTIARY};letter-spacing:.06em'>{it[1]}</div>"); y+=capl+C.G_S
        elif it[0]=="A":
            row(inner,y+C.G_M,"Add a server","",True,False,False)
        else:
            row(inner,y,*it[1:],i==focus_i); y+=pitch
    mask=settings_list_fade(header_bottom,GRID_ROW1,footer_top,depth) if fade else \
        f"clip-path:inset({GRID_ROW1-C.G_S}px 0 {C.H-footer_top+C.G_S}px 0);"
    o.append(f"<div class=a style='left:0;top:0;width:{C.W}px;height:{C.H}px;{mask}'>{''.join(inner)}</div>")
    o.append(f"<div class='a cap' style='left:{x}px;top:{footer_top}px;width:{w}px;color:{C.SECONDARY}'>Sign out of this account. It and its settings leave this Xbox; signing out of a server's only account removes the server too.</div>")
    page("".join(o),'x-accounts-scrolled' + (name or ('' if fade else '-cut')))
# ---------- Settings → Home sections editor (B.2 item 8, owner 12-08: tvOS TVHomeCustomizeOverlay, server-saved) ----------
# Icons: lucide grip-vertical, eye, eye-off, chevrons-up-down (ISC, icons/lucide/LICENSE), inlined.
u = C.u
HOME_ICON = {
 "grip": "<circle cx='9' cy='12' r='1'/><circle cx='9' cy='5' r='1'/><circle cx='9' cy='19' r='1'/><circle cx='15' cy='12' r='1'/><circle cx='15' cy='5' r='1'/><circle cx='15' cy='19' r='1'/>",
 "eye": "<path d='M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0'/><circle cx='12' cy='12' r='3'/>",
 "eye-off": "<path d='M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49'/><path d='M14.084 14.158a3 3 0 0 1-4.242-4.242'/><path d='M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143'/><path d='m2 2 20 20'/>",
 "updown": "<path d='m7 15 5 5 5-5'/><path d='m7 9 5-5 5 5'/>",
}
def home_icon(n, size, color):
    return f"<svg width='{size}' height='{size}' viewBox='0 0 24 24' fill='none' stroke='{color}' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' style='display:block;flex:none'>{HOME_ICON[n]}</svg>"
HOME_ROWS = [("Continue Watching","Server","12 titles",False),("Next Up","Server","8 titles",False),("Weekend Picks","Yours","24 titles",False),
        ("Recently Added Movies","Server","40 titles",False),("Recently Added Series","Server","40 titles",False),("Top Rated","Server","30 titles",False)]
HOME_HIDDEN = [("Trending","Server","20 titles",True),("Documentaries","Server","16 titles",True)]
RH = C.fl(1.5*C.BTN_H)   # row card height
def home_card(o, x, y, w, r, i, focus=False, grabbed=False):
    name, badge, count, hidden = r
    ink = '#111' if focus else '#fff'
    sub = '#555' if focus else '#8a8e96'
    bg = '#fff' if focus else 'rgba(255,255,255,.06)'
    op = 'opacity:.42;' if hidden and not focus else ''
    lift = f"box-shadow:0 {4*u}px {12*u}px rgba(0,0,0,.6);" if grabbed else ''
    isz = C.TOK['top_bar_icon_size']
    handle = home_icon('updown' if grabbed else ('eye-off' if hidden else 'grip'), isz, sub)
    th = RH - 2*C.G_S; tw = C.fl(th*16/9)
    thumbs = "".join(C.artwork((C.POST[(i*3+k) % len(C.POST)] or {}).get('image'), f"width:{tw}px;height:{th}px;border-radius:{C.RAD/2}px;object-fit:cover;flex:none;display:block", "") for k in range(3))
    b = f"<span style='font-size:{C.TXT['cap'][0]}px;padding:0 {3*u}px;border-radius:{3*u}px;border:1px solid {sub};color:{sub}'>{badge}</span>"
    o.append(f"<div class='a{' ring' if focus else ''}' style='left:{x}px;top:{y}px;width:{w}px;height:{RH}px;box-sizing:border-box;padding:0 {8*u}px;border-radius:{C.BTN_H/2}px;background:{bg};color:{ink};display:flex;align-items:center;gap:{C.G_M}px;{op}{lift}'>"
             f"{handle}<div style='flex:1;min-width:0'><div class=t style='font-weight:{600 if focus else 500};color:{ink}'>{name}</div>"
             f"<div class=cap style='display:flex;gap:{C.G_S}px;align-items:center;color:{sub}'>{b}<span>{count}</span></div></div>"
             f"<div style='display:flex;gap:{C.G_S}px'>{thumbs}</div>{home_icon('eye-off' if hidden else 'eye', isz, sub)}</div>")
def home_editor(focus_i=None, grab=None, options=False):
    o=[]; C.backbar(o); title(o, 'Customize Home', None, y=GRID_HDR)
    pills(o, ['Add row', 'Options', 'Done'], -1, GRID_HDR+(TITLE[1]-C.TAB_H)/2, right=True)
    x=C.L; w=C.R-C.L; y0=GRID_ROW1; capl=C.TXT['cap'][1]
    rows = list(HOME_ROWS)
    if grab is not None:
        r = rows.pop(grab[0]); rows.insert(grab[1], r)
    inner=[]; y=y0
    for i, r in enumerate(rows):
        f = (grab is not None and i == grab[1]) or (grab is None and i == focus_i)
        home_card(inner, x, y, w, r, i, focus=f, grabbed=grab is not None and i == grab[1]); y += RH + C.G_S
    y += C.G_S
    inner.append(f"<div class='a cap' style='left:{x+8*u}px;top:{y}px;color:{C.TERTIARY};letter-spacing:.06em'>HIDDEN (2)</div>"); y += capl + C.G_S
    for j, r in enumerate(HOME_HIDDEN):
        home_card(inner, x, y, w, r, 6+j); y += RH + C.G_S
    hint_top = C.B - capl
    stop = hint_top - C.G_M
    C.masked(o, inner, f"-webkit-mask-image:linear-gradient(180deg,{C.FADE_CLEAR} {C.IB['logo'][1]}px,{C.FADE_OPAQUE} {GRID_ROW1}px,{C.FADE_OPAQUE} {stop - C.G_L}px,{C.FADE_CLEAR} {stop}px);")
    hint = ("Up or Down to move · Select to place · Back to cancel" if grab is not None else
            "Select to move this row · Right for row options · Back when done")
    o.append(f"<div class='a cap' style='left:{x}px;top:{hint_top}px;width:{w}px;color:{C.SECONDARY}'>{hint}</div>")
    if options:
        pw = 120*u; px = C.R - pw; py = y0 + focus_i*(RH+C.G_S)
        items = ['Hide row', 'Move to top', 'Move to bottom', 'Delete row']
        body = "".join(f"<div class='t{' ring' if k==0 else ''}' style='height:{C.BTN_H}px;line-height:{C.BTN_H}px;padding:0 {8*u}px;border-radius:{C.BTN_H/2}px;background:{'#fff;color:#111;font-weight:600' if k==0 else 'transparent'};{'color:#FF6B78;' if t=='Delete row' else ''}'>{t}</div>" for k,t in enumerate(items))
        o.append(f"<div class=a style='left:{px}px;top:{py}px;width:{pw}px;padding:{C.G_S}px;box-sizing:border-box;border-radius:{C.TOK['radius']['panel']}px;background:#1C1E23;box-shadow:0 {4*u}px {16*u}px rgba(0,0,0,.6)'>{body}</div>")
    return o
def settings_home_sections():
    page(''.join(home_editor(focus_i=2)),'x-home-edit')
    page(''.join(home_editor(grab=(2, 1))),'x-home-edit-grab')
    page(''.join(home_editor(focus_i=2, options=True)),'x-home-edit-options')
# ---------- Search ----------
def search():
    o=[]
    y=HDR_TOP
    C.topbar(o, "Search")
    fw=C.P["search"]["field_width"]
    o.append(f"<div class='a ring' style='left:{C.L}px;top:{y}px;width:{fw}px;height:{C.BTN_H}px;border-radius:{C.BTN_H/2}px;background:{C.PILL_FILL};display:flex;align-items:center;gap:{C.G_S}px;padding:0 {8*C.u}px;font-size:{C.TXT['body'][0]}px'><svg width='{8*C.u}' height='{8*C.u}' viewBox='0 0 24 24'><circle cx='11' cy='11' r='6.5' fill='none' stroke='#fff' stroke-width='2.2'/><path d='M16 16l4.5 4.5' stroke='#fff' stroke-width='2.2' stroke-linecap='round'/></svg>{C.E(C.sample("search_query", "Title"))}<span style='width:{C.u}px;height:{8*C.u}px;background:#fff;opacity:.8'></span></div>")
    pills(o,['All','Movies','Series','People'],-1,y+(C.BTN_H-C.TAB_H)/2,right=True,chosen=0)
    grid(o,GRID,focus=-1)
    page("".join(o),'x-search')
# ---------- Person ----------
def person():
    o=[]; C.backdrop(o,C.MOVIE); C.backbar(o)
    ib=C.IB; lo=ib['logo']; ph=lo[1]-lo[0]
    o.append(f"{C.artwork(PERSON.get("photo"), f"left:{C.L}px;top:{lo[0]}px;width:{ph}px;height:{ph}px;border-radius:50%;object-fit:cover;object-position:center", "a")}")
    o.append(f"<div class=a style='left:{C.L+ph+C.G_M}px;top:{lo[1]-TITLE[1]}px;height:{TITLE[1]}px;line-height:{TITLE[1]}px;font-size:{TITLE[0]}px;font-weight:700'>{C.E(PERSON['name'])}</div>")
    o.append(f"<div class='a t' style='left:{C.L}px;top:{ib['meta'][0]}px;color:{C.SECONDARY}'>Actor &nbsp;·&nbsp; {C.E(PERSON['birth'])}</div>")
    o.append(f"<div class='a t' style='left:{C.L}px;top:{ib['syn'][0]}px;width:{C.P["info"]["synopsis_width"]}px;display:-webkit-box;-webkit-line-clamp:{C.SYN};-webkit-box-orient:vertical;overflow:hidden;color:{C.WHITE}'>{C.E(PERSON['bio'])}</div>")
    o.append(f"<div class='a t' style='left:{C.L}px;top:{ib['details'][0]}px;color:{C.QUATERNARY}'>2 titles in your library &nbsp;·&nbsp; 96 credits</div>")
    o.append(f"<div class='a h' style='left:{C.L}px;top:{C.LINE}px'>In Your Library</div>")
    n,w,xs=C.fit('poster'); h=C.height("poster"); y=C.LINE+C.D["heading_to_art"]
    for i,(src,t,pos) in enumerate(PERSON["library"]):
        o.append(f"{C.artwork(src, f"left:{xs[i]}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{C.POSTER_RAD}px;object-fit:cover;object-position:{C.E(pos)}", f"a{' ring' if i==0 else ''}")}")
        o.append(f"<div class='a t' style='left:{xs[i]}px;top:{y+h+C.G_S}px;width:{w}px;{'' if i==0 else f"color:{C.TERTIARY}"}'>{C.E(t)}</div>")
    page("".join(o),'x-person')
# ---------- Calendar day view (B.2 item 6) ----------
CALENDAR_TODAY = date(2026, 12, 5)
CALENDAR_QUIET = CALENDAR_TODAY + timedelta(days=1)
CALENDAR_EMPTY = CALENDAR_TODAY + timedelta(days=2)
CALENDAR_RELEASE_DAYS = {
    date(2026, 12, day) for day in (2, 5, 6, 9, 12, 16, 18, 23, 25, 31)
}
CALENDAR_LAYOUT = C.P["calendar"]
CALENDAR_COLORS = C.COLORS["calendar"]


def calendar_fixtures(locale):
    agenda = C.sample("calendar", {}).get("agenda")
    if agenda:
        # Reuse the supplied artwork and display captions to match the approved busy-day mock.
        busy = agenda["Fri"] + agenda["Sun"] + agenda["Mon"]
        quiet = agenda["Sun"][:2]
        # The older fixture has eight releases. Use another sample card to show the fade on row three.
        extra = GRID[len(busy) % len(GRID)]
        busy = [*busy, (extra.get("image"), extra["title"], "Digital release")]
    else:
        episode_time = format_time(time(21), "short", locale=locale)
        busy = [(None, f"Title {i + 1}", f"S03E05 · {episode_time}" if i < 2 else "Digital release")
                for i in range(9)]
        quiet = busy[:2]
    return {CALENDAR_TODAY: busy, CALENDAR_QUIET: quiet}


def calendar_strip(selected, focused, locale):
    width = C.TOK["calendar_day_width"]
    height = C.TOK["calendar_day_height"]
    color = CALENDAR_COLORS
    fade = {3: color["day_outer_alpha"], 2: color["day_next_alpha"]}
    mark_w = C.TOK["calendar_today_width"]
    mark_h = C.TOK["calendar_today_height"]
    mark_bottom = C.TOK["calendar_today_bottom"]
    cells = []
    for offset in range(-3, 4):
        day = selected + timedelta(days=offset)
        chosen = day == selected
        weekday = format_date(day, "cccccc", locale=locale)
        number = format_skeleton("d", day, locale=locale)
        accent = f"color:{C.ACC['text']}" if day in CALENDAR_RELEASE_DAYS else ""
        today = (f"<div class=a style='left:{(width-mark_w)/2}px;bottom:{mark_bottom}px;"
                 f"width:{mark_w}px;height:{mark_h}px;border-radius:{mark_h/2}px;background:{C.WHITE}'></div>"
                 if day == CALENDAR_TODAY else "")
        cells.append(
            f"<div style='position:relative;width:{width}px;height:{height}px;border-radius:{height/2}px;"
            f"display:flex;flex-direction:column;align-items:center;justify-content:center;white-space:nowrap;"
            f"opacity:{fade.get(abs(offset), 1)};{C.pill_style(chosen, chosen and focused)}'>"
            f"<div style='font-size:{C.TXT['cap'][0]}px;opacity:{color['weekday_alpha']}'>{C.E(weekday)}</div>"
            f"<div style='font-size:{C.TXT['body'][0]}px;font-weight:600;{accent}'>{C.E(number)}</div>{today}</div>"
        )
    return (f"<div class=row style='left:{C.W/2}px;top:{CALENDAR_LAYOUT['strip_top']}px;"
            f"transform:translateX(-50%)'>{''.join(cells)}</div>")


def calendar_day(selected, *, top_focus="", focus="strip", locale=Locale("en")):
    locale = Locale.parse(locale)
    rtl = locale.character_order == "right-to-left"
    direction = "rtl" if rtl else "ltr"
    o = []
    C.topbar(o, "Calendar", focus=top_focus)
    o.append(f"<div class=a dir='{direction}' style='inset:0'>")

    y = CALENDAR_LAYOUT["header_top"]
    month = format_skeleton("yMMM", selected, locale=locale)
    month_icon = C.lucide("calendar-days", C.TXT["body"][0])
    button_style = (f"top:{y}px;height:{C.TAB_H}px;border-radius:{C.TAB_H/2}px;padding:0 {C.G_M}px;"
                    f"display:flex;align-items:center;gap:{C.G_S}px;white-space:nowrap")
    o.append(f"<div class='a t' style='inset-inline-start:{C.L}px;{button_style};"
             f"{C.pill_style(focused=focus == 'month')}'>{month_icon}<bdi>{C.E(month)}</bdi></div>")

    # Shift the triangle by one sixth of its height to centre the ink on the pill's centre line.
    triangle = (f"<svg aria-hidden='true' width='{3.6*C.u}px' height='{2*C.u}px' viewBox='0 0 3.6 2' "
                f"style='transform:translateY({C.u/3}px)'><path fill='currentColor' d='M0 0H3.6L1.8 2Z'/></svg>")
    o.append(f"<div class='a t' style='inset-inline-end:{C.W-C.R}px;{button_style};"
             f"{C.pill_style(focused=focus == 'filter')}'>Following{triangle}</div>")
    o.append(calendar_strip(selected, not top_focus and focus == "strip", locale))

    grid_top = CALENDAR_LAYOUT["grid_top"]
    cards = calendar_fixtures(locale).get(selected)
    if cards:
        count, width, xs = C.fit("land")
        height = C.height("land")
        parts = []
        for i, (art, title, caption) in enumerate(cards):
            row, col = divmod(i, count)
            x = C.W - xs[col] - width if rtl else xs[col]
            y = grid_top + row * CALENDAR_LAYOUT["grid_pitch"]
            parts.append(C.artwork(art, f"left:{x}px;top:{y}px;width:{width}px;height:{height}px;"
                                   f"border-radius:{C.RAD}px;object-fit:cover", "a"))
            labels = f"left:{x}px;width:{width}px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis"
            title_top = y + height + C.G_S
            parts.append(f"<div class='a t' style='{labels};top:{title_top}px'>{C.E(title)}</div>")
            parts.append(f"<div class='a cap' style='{labels};top:{title_top+C.TXT['body'][1]}px'>{C.E(caption)}</div>")
        C.masked(o, parts, C.grid_mask(grid_top, grid_top))
    else:
        pattern = locale.datetime_skeletons.get("MMMMEEEEd") or locale.datetime_skeletons["MMMMEd"]
        day = format_date(selected, re.sub(r"E+", "EEEE", pattern.pattern), locale=locale)
        icon = C.lucide("calendar-x", C.TOK["calendar_empty_icon_size"], stroke=1.5,
                        color=C.rgba(C.WHITE, CALENDAR_COLORS["empty_icon_alpha"]))
        o.append(f"<div class='a cap' style='left:0;right:0;top:{grid_top}px;bottom:{C.H-C.B}px;"
                 f"display:flex;flex-direction:column;align-items:center;justify-content:center;gap:{C.G_S}px;"
                 f"color:{C.SECONDARY}'>{icon}<div>Nothing scheduled for "
                 f"<strong style='color:{C.WHITE};font-weight:600'>{C.E(day)}</strong>.</div></div>")
    o.append("</div>")
    return "".join(o)


# ---------- Settings ----------
def settings():
    o=[]; C.backbar(o); title(o,'Settings')
    cats=['Account','Playback','Audio','Subtitles','Display','Network','About']
    cw=(C.R-C.L)/4; y0=HDR_TOP+TITLE[1]+C.G_L
    for i,c in enumerate(cats):
        sel=i==1
        o.append(f"<div class='a t' style='left:{C.L}px;top:{y0+i*(C.BTN_H+C.G_S)}px;width:{cw}px;height:{C.BTN_H}px;line-height:{C.BTN_H}px;padding:0 {8*C.u}px;border-radius:{C.BTN_H/2}px;{'background:rgba(255,255,255,.14);font-weight:600' if sel else f"color:{C.TERTIARY}"}'>{c}</div>")
    rows=[('Video quality','Auto'),('Match display resolution','On'),('Autoplay next episode','On'),('Skip intros','Ask'),('Resume from','Where I left off'),('Speed test','Run test')]
    x=C.L+cw+C.G_L; rw=C.R-x
    for i,(k,v) in enumerate(rows):
        f=i==0
        o.append(f"<div class='a t{' ring' if f else ''}' style='left:{x}px;top:{y0+i*(C.BTN_H+C.G_S)}px;width:{rw}px;height:{C.BTN_H}px;padding:0 {8*C.u}px;border-radius:{6*C.u}px;display:flex;align-items:center;background:{'#fff;color:#111' if f else 'rgba(255,255,255,.06)'}'><span style='flex:1;font-weight:{600 if f else 500}'>{k}</span><span style='color:{'#555' if f else '#8a8e96'};margin-right:{C.G_S}px'>{v}</span>{'›'}</div>")
    o.append(f"<div class='a cap' style='left:{x}px;top:{y0+len(rows)*(C.BTN_H+C.G_S)+C.G_S}px;width:{rw}px;font-size:{C.TXT['body'][0]}px'>Auto picks the best version your connection and TV can play.</div>")
    page("".join(o),'x-settings')
# ---------- Settings → Accent colour (B.2 item 8; draft 12-07) ----------
ACCENT_PRESETS = ["#4F46E5", "#0EA5E9", "#10B981", "#F59E0B", "#EF4444", "#EC4899", "#8B5CF6", "#64748B"]
# Custom palette (owner 12-07): 12 of Tailwind's hue families, about evenly round the wheel, no greys,
# in shades 400 / 500 / 600.
ACCENT_CUSTOM = [
    ("#F87171", "#EF4444", "#DC2626"), ("#FB923C", "#F97316", "#EA580C"), ("#FBBF24", "#F59E0B", "#D97706"),
    ("#FACC15", "#EAB308", "#CA8A04"), ("#A3E635", "#84CC16", "#65A30D"), ("#4ADE80", "#22C55E", "#16A34A"),
    ("#2DD4BF", "#14B8A6", "#0D9488"), ("#22D3EE", "#06B6D4", "#0891B2"), ("#60A5FA", "#3B82F6", "#2563EB"),
    ("#818CF8", "#6366F1", "#4F46E5"), ("#C084FC", "#A855F7", "#9333EA"), ("#F472B6", "#EC4899", "#DB2777"),
]
SWATCH = C.TAB_H            # swatch = tab height (14u)


def swatch(x, y, fill, selected=False, focused=False):
    check = (f"<div class=a style='inset:0;display:grid;place-items:center'>{C.lucide('check', C.TOK['top_bar_icon_size'], stroke=3, color='#fff')}</div>"
             if selected else "")
    return (f"<div class='a{' ring' if focused else ''}' style='left:{x}px;top:{y}px;width:{SWATCH}px;height:{SWATCH}px;"
            f"border-radius:50%;background:{fill}'>{check}</div>")


def settings_frame(o, row_label, cat='Appearance'):
    C.backbar(o); title(o, 'Settings')
    cats = ['Account', 'Playback', 'Audio', 'Subtitles', 'Appearance', 'About']
    cw = (C.R - C.L)/4; y0 = HDR_TOP + TITLE[1] + C.G_L
    for i, c in enumerate(cats):
        sel = c == cat
        o.append(f"<div class='a t' style='left:{C.L}px;top:{y0+i*(C.BTN_H+C.G_S)}px;width:{cw}px;height:{C.BTN_H}px;line-height:{C.BTN_H}px;padding:0 {8*C.u}px;border-radius:{C.BTN_H/2}px;{'background:rgba(255,255,255,.14);font-weight:600' if sel else f'color:{C.TERTIARY}'}'>{c}</div>")
    x = C.L + cw + C.G_L
    if row_label:
        o.append(f"<div class='a t' style='left:{x}px;top:{y0}px;color:{C.SECONDARY}'>{row_label}</div>")
        return x, y0 + C.TXT['body'][1] + C.G_M
    return x, y0


def settings_accent(focus=9, stored="#0EA5E9", name="x-settings-accent"):
    o = []
    x, y = settings_frame(o, "Accent colour")
    fills = ["conic-gradient(from 45deg,#4b4f57,#8a8e96,#4b4f57)"] + ACCENT_PRESETS + ["conic-gradient(#ef4444,#f59e0b,#84cc16,#06b6d4,#4f46e5,#d946ef,#ef4444)"]
    custom = stored is not None and stored not in ACCENT_PRESETS
    for i, f in enumerate(fills):
        sel = (i == 0 and stored is None) or (0 < i < 9 and ACCENT_PRESETS[i-1] == stored) or (i == 9 and custom)
        o.append(swatch(x + i*(SWATCH + C.G_M), y, f, sel, i == focus))
    labels = ["Server · your server's colour"] + ACCENT_PRESETS + ["Custom"]
    o.append(f"<div class='a cap' style='left:{x}px;top:{y+SWATCH+C.G_M}px;color:{C.TERTIARY}'>{C.E(labels[focus])}</div>")
    page("".join(o), name)


def settings_custom(focus=(6, 2), stored="#14B8A6"):
    o = []
    settings_frame(o, "Accent colour")
    o.append(f"<div class=a style='inset:0;background:{C.rgba(C.COLORS['scrim']['dialog']['color'], C.COLORS['scrim']['dialog']['alpha'])}'></div>")
    pad = C.G_L; cols = len(ACCENT_CUSTOM)
    gw = cols*SWATCH + (cols-1)*C.G_S
    w = gw + 2*pad
    title_size, title_line = C.text("dialog_title")
    h = pad + title_line + C.G_S + C.TXT['cap'][1] + C.G_M + 3*SWATCH + 2*C.G_S + C.G_M + C.TXT['cap'][1] + pad
    px = C.fl((C.W - w)/2); py = C.fl((C.H - h)/2)
    o.append(f"<div class=a style='left:{px}px;top:{py}px;width:{w}px;height:{h}px;border-radius:{C.TOK['radius']['dialog']}px;background:{C.color('surface.dialog')}'></div>")
    o.append(f"<div class=a style='left:{px+pad}px;top:{py+pad}px;font-size:{title_size}px;line-height:{title_line}px;font-weight:700'>Custom accent</div>")
    gy = py + pad + title_line + C.G_S
    o.append(f"<div class='a cap' style='left:{px+pad}px;top:{gy}px;color:{C.TERTIARY}'>Left and Right change the colour, Up and Down the shade</div>")
    gy += C.TXT['cap'][1] + C.G_M
    for c, shades in enumerate(ACCENT_CUSTOM):
        for r, hexv in enumerate(shades):
            o.append(swatch(px + pad + c*(SWATCH + C.G_S), gy + r*(SWATCH + C.G_S), hexv, hexv == stored, (c, r) == focus))
    fx = ACCENT_CUSTOM[focus[0]][focus[1]]
    o.append(f"<div class='a cap' style='left:{px+pad}px;top:{gy+3*SWATCH+2*C.G_S+C.G_M}px;color:{C.TERTIARY}'>{fx}</div>")
    page("".join(o), "x-settings-custom")


# ---------- Settings → choice rows: panel (PM-Settings-6, owner 12-07); cycle kept as the rejected comparison ----------
PLAYBACK_ROWS = [("Max resolution", "Auto"), ("Max bitrate", "40 Mbps"), ("Auto-play next episode", "On"),
                 ("Skip intros", "Ask"), ("Skip credits", "Off")]
BITRATES = ["Auto", "120 Mbps", "80 Mbps", "40 Mbps", "20 Mbps", "10 Mbps", "4 Mbps"]


def settings_rows(o, focus=1, values=None, dots=None):
    x, y0 = settings_frame(o, None, 'Playback')
    rw = C.R - x
    for i, (k, v) in enumerate(PLAYBACK_ROWS):
        v = (values or {}).get(i, v); f = i == focus
        chev = "<span style='opacity:.6'>›</span>" if v not in ("On", "Off") and not dots else ""
        o.append(f"<div class='a t{' ring' if f else ''}' style='left:{x}px;top:{y0+i*(C.BTN_H+C.G_S)}px;width:{rw}px;height:{C.BTN_H}px;padding:0 {8*C.u}px;border-radius:{C.BTN_H/2}px;display:flex;align-items:center;gap:{C.G_S}px;background:{'#fff;color:#111' if f else 'rgba(255,255,255,.06)'}'><span style='flex:1;font-weight:{600 if f else 500}'>{k}</span><span style='color:{'#555' if f else '#8a8e96'}'>{v}</span>{chev}</div>")
        if f and dots:
            n, k2 = dots; d = 3*C.u
            dx = x + rw - 8*C.u - n*d - (n-1)*2*C.u; dy = y0 + i*(C.BTN_H+C.G_S) + C.BTN_H - 5*C.u
            for j in range(n):
                o.append(f"<div class=a style='left:{dx+j*(d+2*C.u)}px;top:{dy}px;width:{d}px;height:{d}px;border-radius:50%;background:{'#111' if j == k2 else 'rgba(0,0,0,.25)'}'></div>")
    hy = y0 + len(PLAYBACK_ROWS)*(C.BTN_H+C.G_S) + C.G_S
    return x, rw, hy


def settings_choice_panel():
    o = []
    x, rw, hy = settings_rows(o)
    o.append(f"<div class='a cap' style='left:{x}px;top:{hy}px;width:{rw}px;color:{C.TERTIARY}'>The highest bitrate Bale asks the server for. Auto follows your connection.</div>")
    o.append(f"<div class=a style='inset:0;background:{C.rgba(C.COLORS['scrim']['dialog']['color'], C.COLORS['scrim']['dialog']['alpha'])}'></div>")
    pad = C.G_L; w = C.fl((C.R - C.L)/3)
    title_size, title_line = C.text("dialog_title")
    lh = C.BTN_H; n = len(BITRATES)
    h = pad + title_line + C.G_S + C.TXT['cap'][1] + C.G_M + n*lh + (n-1)*C.G_S + pad
    px = C.fl((C.W - w)/2); py = C.fl((C.H - h)/2)
    o.append(f"<div class=a style='left:{px}px;top:{py}px;width:{w}px;height:{h}px;border-radius:{C.TOK['radius']['dialog']}px;background:{C.color('surface.dialog')}'></div>")
    o.append(f"<div class=a style='left:{px+pad}px;top:{py+pad}px;font-size:{title_size}px;line-height:{title_line}px;font-weight:700'>Max bitrate</div>")
    y = py + pad + title_line + C.G_S
    o.append(f"<div class='a cap' style='left:{px+pad}px;top:{y}px;color:{C.TERTIARY}'>Back closes without a change</div>")
    y += C.TXT['cap'][1] + C.G_M
    cur = BITRATES.index("40 Mbps"); foc = cur
    for i, v in enumerate(BITRATES):
        f = i == foc; sel = i == cur
        chk = C.lucide('check', C.TOK['top_bar_icon_size'], stroke=3, color='#111' if f else C.ACC['mark']) if sel else ""
        o.append(f"<div class='a t{' ring' if f else ''}' style='left:{px+pad}px;top:{y+i*(lh+C.G_S)}px;width:{w-2*pad}px;height:{lh}px;padding:0 {8*C.u}px;border-radius:{lh/2}px;display:flex;align-items:center;background:{'#fff;color:#111;font-weight:600' if f else 'transparent'}'><span style='flex:1'>{v}</span>{chk}</div>")
    page("".join(o), "x-settings-choice-panel")


def settings_choice_cycle():
    o = []
    x, rw, hy = settings_rows(o, values={1: "20 Mbps"}, dots=(len(BITRATES), BITRATES.index("20 Mbps")))
    o.append(f"<div class='a cap' style='left:{x}px;top:{hy}px;width:{rw}px;color:{C.TERTIARY}'>Select steps to the next value: 40 Mbps → 20 Mbps → 10 Mbps → 4 Mbps → Auto → …</div>")
    page("".join(o), "x-settings-choice-cycle")


# ---------- Settings categories (B.2 item 8 rows, owner 12-07): groups, panels, dimmed locked rows, descriptions ----------
SUB_ROWS = [("", [("When to show subtitles", "Auto", 1), ("Subtitle language", "English", 1), ("Forced subtitles", "On", 0)]),
            ("Look", [("Use Xbox caption settings", "On", 0), ("Keep look on this Xbox only", "Off", 0), ("Font size", "Medium", 1),
                      ("Font", "Default", 1), ("Colour", "White", 1), ("Opacity", "100 %", 1), ("Outline", "On", 0),
                      ("Outline colour", "Black", 1), ("Background style", "None", 1), ("Background opacity", "75 %", 1),
                      ("Background colour", "Black", 1), ("Position", "Bottom", 1), ("Reset look", "", 0)])]
SUB_LOCKED = {"Keep look on this Xbox only", "Font size", "Font", "Colour", "Opacity", "Outline", "Outline colour",
              "Background style", "Background opacity", "Background colour", "Position"}
APP_ROWS = [("", [("Accent colour", "Server", 1), ("Home sections", "", 1)]),
            ("Top menu", [("Show audiobooks", "Off", 0)]),
            ("Cards", [("Show age rating", "On", 0)]),
            ("Language", [("Description language", "Server default", 1)])]


def settings_cat(cat, groups, focus, scroll=0, help_text="", locked=frozenset(), name="x-settings-cat"):
    o = []
    x, y0 = settings_frame(o, None, cat)
    rw = C.R - x; y = y0 - scroll; cap = C.TXT['cap'][1]
    help_top = C.B - 2*cap                      # description: up to two lines on the bottom safe edge
    for head, rows in groups:
        if head:
            y += C.G_S
            if y > y0 - cap:
                o.append(f"<div class='a cap' style='left:{x+8*C.u}px;top:{y}px;color:{C.TERTIARY};letter-spacing:.06em;text-transform:uppercase'>{head}</div>")
            y += cap + C.G_S
            if head == "Look":
                sh = 2*C.BTN_H
                if y >= y0 - 1 and y + sh <= help_top - C.G_M:
                    o.append(f"<div class=a style='left:{x}px;top:{y}px;width:{rw}px;height:{sh}px;border-radius:{C.BTN_H/2}px;background:linear-gradient(135deg,#3a4150,#1d222b);display:flex;align-items:flex-end;justify-content:center;padding-bottom:{C.G_M}px'><span style='font-size:{C.TXT['body'][0]*1.15}px;font-weight:600;color:#fff;text-shadow:0 0 3px #000,0 0 3px #000'>Subtitles will look like this</span></div>")
                y += sh + C.G_S
        for k, v, panel in rows:
            if y >= y0 - 1 and y + C.BTN_H <= help_top - C.G_M:
                f = k == focus; dim = k in locked
                chev = "<span style='opacity:.6'>›</span>" if panel else ""
                destr = k == "Reset look"
                bg = '#fff;color:#111' if f else 'rgba(255,255,255,.06)'
                o.append(f"<div class='a t{' ring' if f else ''}' style='left:{x}px;top:{y}px;width:{rw}px;height:{C.BTN_H}px;padding:0 {8*C.u}px;border-radius:{C.BTN_H/2}px;display:flex;align-items:center;gap:{C.G_S}px;background:{bg};{('opacity:.55;' if f else 'opacity:.4;') if dim else ''}{('color:#D22F3F;' if f else 'color:#FF6B78;') if destr else ''}'><span style='flex:1;font-weight:{600 if f else 500}'>{k}</span><span style='color:{'#555' if f else '#8a8e96'}'>{v}</span>{chev}</div>")
            y += C.BTN_H + C.G_S
    if help_text:
        o.append(f"<div class='a cap' style='left:{x}px;top:{help_top}px;width:{rw}px;color:{C.SECONDARY};display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden'>{help_text}</div>")
    page("".join(o), name)


# ---------- Polish: Person v2 (filmography fills the row; titles not in the library are text cards) ----------
def person2():
    o=[]; C.backdrop(o,C.MOVIE); C.backbar(o)
    ib=C.IB; lo=ib['logo']; ph=lo[1]-lo[0]
    o.append(f"{C.artwork(PERSON.get("photo"), f"left:{C.L}px;top:{lo[0]}px;width:{ph}px;height:{ph}px;border-radius:50%;object-fit:cover;object-position:center", "a")}")
    o.append(f"<div class=a style='left:{C.L+ph+C.G_M}px;top:{lo[1]-TITLE[1]}px;height:{TITLE[1]}px;line-height:{TITLE[1]}px;font-size:{TITLE[0]}px;font-weight:700'>{C.E(PERSON['name'])}</div>")
    o.append(f"<div class='a t' style='left:{C.L}px;top:{ib['meta'][0]}px;color:{C.SECONDARY}'>Actor &nbsp;·&nbsp; {C.E(PERSON['birth'])}</div>")
    o.append(f"<div class='a t' style='left:{C.L}px;top:{ib['syn'][0]}px;width:{C.P["info"]["synopsis_width"]}px;display:-webkit-box;-webkit-line-clamp:{C.SYN};-webkit-box-orient:vertical;overflow:hidden;color:{C.WHITE}'>{C.E(PERSON['bio'])}</div>")
    o.append(f"<div class='a t' style='left:{C.L}px;top:{ib['details'][0]}px;color:{C.QUATERNARY}'>2 in your library &nbsp;·&nbsp; 96 credits</div>")
    o.append(f"<div class='a h' style='left:{C.L}px;top:{C.LINE}px'>Filmography<span style='margin-left:{C.G_S}px;font-size:{C.TXT['body'][0]}px;font-weight:500;color:{C.QUATERNARY}'>In your library first</span></div>")
    nn,w,xs=C.fit('poster'); h=C.height("poster"); y=C.LINE+C.D["heading_to_art"]
    films = PERSON["filmography"]
    for i,(t,yr,src,pos) in enumerate(films[:nn]):
        x=xs[i]
        if src: o.append(f"{C.artwork(src, f"left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{C.POSTER_RAD}px;object-fit:cover;object-position:{C.E(pos)}", f"a{' ring' if i==0 else ''}")}")
        else: o.append(f"<div class=a style='left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{C.POSTER_RAD}px;background:rgba(255,255,255,.06);border:{C.u/2}px dashed rgba(255,255,255,.14);display:flex;flex-direction:column;justify-content:flex-end;padding:{C.G_S}px'><div class=t style='font-weight:600;color:#c8ccd2;line-height:{C.TXT['body'][1]}px'>{C.E(t)}</div></div>")
        o.append(f"<div class='a t' style='left:{x}px;top:{y+h+C.G_S}px;width:{w}px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;{'' if i==0 else f"color:{C.TERTIARY}" if src else f"color:{C.QUATERNARY}"}'>{C.E(t) if src else C.E(yr)}</div>")
    page("".join(o),'x-person2')
# ---------- Calendar alternatives ----------
# ---------- Person options (library-only filmography, as Silo returns it) ----------
def person_head(o,backdrop_on=True):
    if backdrop_on: C.backdrop(o,C.MOVIE)
    C.backbar(o)
    ib=C.IB; lo=ib['logo']; ph=lo[1]-lo[0]
    o.append(f"{C.artwork(PERSON.get("photo"), f"left:{C.L}px;top:{lo[0]}px;width:{ph}px;height:{ph}px;border-radius:50%;object-fit:cover;object-position:center", "a")}")
    o.append(f"<div class=a style='left:{C.L+ph+C.G_M}px;top:{lo[1]-TITLE[1]}px;height:{TITLE[1]}px;line-height:{TITLE[1]}px;font-size:{TITLE[0]}px;font-weight:700'>{C.E(PERSON['name'])}</div>")
    o.append(f"<div class='a t' style='left:{C.L}px;top:{ib['meta'][0]}px;color:{C.SECONDARY}'>{C.E(PERSON['birth'])}</div>")
    o.append(f"<div class='a t' style='left:{C.L}px;top:{ib['syn'][0]}px;width:{C.P["info"]["synopsis_width"]}px;display:-webkit-box;-webkit-line-clamp:{C.SYN};-webkit-box-orient:vertical;overflow:hidden;color:{C.WHITE}'>{C.E(PERSON['bio'])}</div>")
def works_row(o,items,filters):
    p="".join(f"<div class=t style='height:{C.TAB_H}px;line-height:{C.TAB_H}px;padding:0 {C.G_M}px;border-radius:{C.TAB_H/2}px;{C.pill_style(i==0)}'>{C.E(f)}</div>" for i,f in enumerate(filters))
    o.append(f"<div class=row style='left:{C.L}px;top:{C.LINE-(C.TAB_H-C.TXT['head'][1])/2}px'><div class=h style='margin-right:{C.G_M}px'>In Your Library</div>{p}</div>")
    n,w,xs=C.fit('poster'); h=C.height("poster"); y=C.LINE+C.D["heading_to_art"]
    row=[]
    for i,(src,t,pos) in enumerate(items[:n+1]):   # the next card sits in its slot past the content edge
        x=xs[0]+i*C.pitch("poster")
        row.append(f"{C.artwork(src, f"left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{C.POSTER_RAD}px;object-fit:cover;object-position:{C.E(pos)}", f"a{' ring' if i==0 else ''}")}")
        row.append(f"<div class='a t' style='left:{x}px;top:{y+h+C.G_S}px;width:{w}px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;{'' if i==0 else f"color:{C.TERTIARY}"}'>{C.E(t)}</div>")
    C.masked(o, row, C.row_mask())
DJ = PERSON["library"]
def personP1():
    o=[]; person_head(o); o.append(f"<div class='a t' style='left:{C.L}px;top:{C.IB['details'][0]}px;color:{C.QUATERNARY}'>Actor &nbsp;·&nbsp; 2 titles in your library</div>")
    works_row(o,DJ,['All 2','Movies 2']); page("".join(o),'x-personP1')
def personP2():
    o=[]; person_head(o,backdrop_on=False)
    o.append(f"<div class='a t' style='left:{C.L}px;top:{C.IB['details'][0]}px;color:{C.QUATERNARY}'>Actor &nbsp;·&nbsp; 2 titles in your library</div>")
    works_row(o,DJ,['All 2','Movies 2']); page("".join(o),'x-personP2')
def personP3():
    o=[]; person_head(o); o.append(f"<div class='a t' style='left:{C.L}px;top:{C.IB['details'][0]}px;color:{C.QUATERNARY}'>Actor &nbsp;·&nbsp; 14 titles in your library</div>")
    works_row(o,[(item.get("image"), item["title"], "center") for item in GRID[:10]],['All 14','Movies 12','Series 2']); page("".join(o),'x-personP3')


if __name__ == "__main__":
    library_grid()
    library_grid(True)
    library_az()
    library_az(True)
    collection()
    library_collections()
    library_collections_shelves()
    settings_accounts()
    settings_accounts_scrolled(); settings_accounts_scrolled(False)
    settings_accounts_scrolled(depth=(C.BTN_H+C.G_S)*0.75, name='-deep')
    settings_home_sections()
    favorites_empty()
    search()
    person()
    for name, selected, top_focus in (
        ("x-calendar", CALENDAR_TODAY, C.TOPBAR_FOCUS),
        ("x-calendar-quiet", CALENDAR_QUIET, ""),
        ("x-calendar-empty", CALENDAR_EMPTY, ""),
        ("x-calendar-topbar", CALENDAR_TODAY, "Calendar"),
    ):
        page(calendar_day(selected, top_focus=top_focus), name)
    settings()
    settings_accent()
    settings_custom()
    settings_choice_panel()
    settings_choice_cycle()
    settings_cat('Subtitles', SUB_ROWS, "When to show subtitles", locked=SUB_LOCKED,
                 help_text="Auto shows subtitles when the audio is in a language other than yours. Always shows them for every title; Off never shows them, except forced subtitles if that is on.",
                 name="x-settings-subtitles")
    settings_cat('Subtitles', SUB_ROWS, "Font size", locked=SUB_LOCKED, scroll=3*(C.BTN_H+C.G_S),
                 help_text="Locked while Use Xbox caption settings is on: subtitles follow the console's caption style. Turn it off to set your own.",
                 name="x-settings-subtitles-look")
    settings_cat('Appearance', APP_ROWS, "Description language",
                 help_text="Translates descriptions and taglines into this language when your server has a translation. Titles always stay in their original language.",
                 name="x-settings-appearance")
    person2()
    personP1()
    personP2()
    personP3()
