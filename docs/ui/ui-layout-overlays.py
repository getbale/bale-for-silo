# /// script
# dependencies = ["babel"]
# ///
from calendar import Calendar
from datetime import date

from babel import Locale
from babel.dates import format_date, format_skeleton

from importlib import import_module
from pathlib import Path
import json
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
C = import_module("ui-layout-gen")
PAGES = import_module("ui-layout-pages")
fit_rows = import_module("ui-tokens").menu_fit

# Dialogs and menus use the shared TV layout tokens.
DIALOG = C.P["dialog"]
MENU = C.P["menu"]
SCRIM = f"<div class=a style='inset:0;background:{C.fill("scrim.dialog")}'></div>"
CARD_W, PAD = DIALOG["width"], DIALOG["padding"]
CARD_R = C.TOK["radius"]["dialog"]
FLOATING_SHADOW = f"0 {C.TOK['shadow']['offset_y']}px {C.TOK['shadow']['blur']}px {C.fill('shadow')}"
DIALOG_TITLE = C.text("dialog_title")

def page(body,name):
    open(name+'.html','w').write(f"<html><head><meta charset=utf-8><style>{C.css()}</style></head><body><div id=c>{body}</div></body></html>")
def base():
    return "".join(C.movie(False)).replace(" ring", "")  # Hide focus on the page behind the overlay.


def dialog(title,body_html,buttons,focus=0):
    # centred on the safe area; width = half the content width; buttons split the inner width (one button = half)
    nb = len(buttons)
    widths = {1: DIALOG["one_button_width"], 2: DIALOG["two_button_width"]}
    bw = widths[nb] if nb in widths else C.fl((DIALOG["inner_width"] - (nb-1)*C.G_M)/nb)

    def button_style(index, kind):
        if index == focus:
            ink = C.color("destructive.light") if kind == "danger" else C.INK
            return f"background:{C.FOCUSED_FILL};color:{ink}"
        ink = C.color("destructive.dark") if kind == "danger" else C.WHITE
        return f"background:{C.PILL_FILL};color:{ink}"

    bs="".join(f"<div class='t{' ring' if i==focus else ''}' style='width:{bw}px;height:{C.BTN_H}px;line-height:{C.BTN_H}px;border-radius:{float(C.D['button_radius'])}px;text-align:center;font-weight:600;{button_style(i,k)}'>{C.E(l)}</div>" for i,(l,k) in enumerate(buttons))
    return (SCRIM+f"<div class=a style='left:{float(DIALOG["left"])}px;top:{float(DIALOG["centre_y"])}px;transform:translateY(-50%);width:{CARD_W}px;padding:{PAD}px;border-radius:{CARD_R}px;background:{C.color('surface.dialog')};box-shadow:{FLOATING_SHADOW};text-align:center'>"
            f"<div class=h style='font-size:{DIALOG_TITLE[0]}px;line-height:{DIALOG_TITLE[1]}px'>{C.E(title)}</div>{body_html}"
            f"<div style='display:flex;justify-content:center;gap:{C.G_M}px;margin-top:{C.G_L}px'>{bs}</div></div>")
# ---------- Menus and pickers (ui-spec §B.3) ----------
# A row with details is 24u in two lines, the choice on top (body) and its details below (caption, tertiary; #555 focused);
# a row without is one 20u line. A focused row is a pill (radius half its height). The panel is right-anchored on the content
# edge with its bottom level with the opener, capped so it never rises past the safe top: then it shows whole rows plus, at
# each end that can still scroll, a hint that is half of the row it cuts, fading linearly from opaque to 0. The capping math
# mirrors Bale.Core's OverlayMenuLayout (OverlayLayoutTests checks the numbers printed below).
ROW1, ROW2 = (C.TOK[key] for key in ("menu_row_height", "menu_detail_row_height"))
MENU_PAD, MENU_HDR = MENU["padding"], MENU["header_height"]
HINTS = {ROW1: MENU["one_line_hint"], ROW2: MENU["two_line_hint"]}


def hint(height):
    return HINTS[height]


def menu_fit(heights, available, divider):
    size = fit_rows(heights, available, MENU_HDR, MENU_PAD, divider, hint)
    return {"height": size["height"], "rows": size["rows_height"],
            "whole": size["whole_rows"], "capped": size["is_capped"]}


def menu_window(heights, frame, previous_first, focused):
    n=len(heights)
    above=lambda f: hint(heights[f-1]) if f>0 else 0
    below=lambda l: hint(heights[l+1]) if l<n-1 else 0
    extent=lambda f,l: above(f)+sum(heights[f:l+1])+below(l)
    def last_from(f):
        l=f
        while l+1<n and extent(f,l+1)<=frame: l+=1
        return l
    def first_to(l):
        f=l
        while f>0 and extent(f-1,l)<=frame: f-=1
        return f
    last_first=first_to(n-1); focused=min(max(focused,0),n-1)
    first=min(max(previous_first,0),last_first)
    if focused<first: first=focused
    elif focused>last_from(first): first=first_to(focused)
    first=min(max(first,0),last_first); last=last_from(first)
    return {'first':first,'offset':sum(heights[:first])-above(first),'height':extent(first,last),'above':above(first),'below':below(last)}
def menu_row(r, f, x, y, w):
    t,val,kind=r; h=ROW2 if val else ROW1; right={'chev':'›','check':'✓','':''}[kind]
    label=f"color:{C.INK};font-weight:600" if f else f"color:{C.WHITE}"
    if val:
        text=(f"<div style='flex:1;min-width:0;margin-right:{C.G_S if right else 0}px'>"
              f"<div class=t style='white-space:nowrap;overflow:hidden;text-overflow:ellipsis;{label}'>{C.E(t)}</div>"
              f"<div class=cap style='white-space:nowrap;overflow:hidden;text-overflow:ellipsis;font-weight:400;color:{'#555' if f else C.TERTIARY}'>{C.E(val)}</div></div>")
    else:
        text=f"<span class=t style='flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;margin-right:{C.G_S if right else 0}px;{label}'>{C.E(t)}</span>"
    mark=f"<span class=t style='width:{float(C.TOK["button_icon_size"])}px;text-align:center;{f'color:{C.ACC["mark"]};font-weight:700' if kind=='check' else f"color:{C.INK}" if f else ''}'>{right}</span>"
    radius = MENU["two_line_radius"] if val else MENU["one_line_radius"]
    return (f"<div class=a style='left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{radius}px;{f'background:{C.FOCUSED_FILL};' if f else ''}"
            f"display:flex;align-items:center;padding:0 {C.G_M}px'>{text}{mark}</div>"), h
def panel(header,rows,focus=0,back=False,first=0):
    # `rows`: (label, details, mark) or None for the separator between action groups (dropped when the list is capped)
    items=[r for r in rows if r is not None]; heights=[ROW2 if r[1] else ROW1 for r in items]
    fit=menu_fit(heights, C.IB['buttons'][1]-C.T, divider=C.G_S if None in rows else 0)
    pw=MENU["width"]; x=float(MENU["left"]); y=C.IB['buttons'][1]-fit['height']
    o=[f"<div class=a style='inset:0;background:{C.fill('scrim.menu')}'></div><div class=a style='left:{x}px;top:{y}px;width:{pw}px;height:{fit['height']}px;border-radius:{C.TOK['radius']['panel']}px;background:{C.color('surface.panel')};box-shadow:{FLOATING_SHADOW};overflow:hidden'>"]
    count=f"<span class=cap style='margin-left:{C.G_S}px;font-size:{C.TXT['body'][0]}px;font-weight:500'>{len(items)}</span>" if fit['capped'] else ""
    o.append(f"<div class='a h' style='left:{MENU_PAD+C.G_M}px;top:{MENU_PAD+C.G_S/2}px'>{('‹&nbsp; ' if back else '')+C.E(header)}{count}</div>")
    vt=MENU_PAD+MENU_HDR; iw=MENU["inner_width"]
    if not fit['capped']:
        yy=vt; k=0
        for r in rows:
            if r is None:
                o.append(f"<div class=a style='left:{MENU_PAD+C.G_S}px;top:{yy+C.G_S/2-0.5}px;width:{iw-2*C.G_S}px;height:1px;background:{C.PILL_FILL}'></div>"); yy+=C.G_S; continue
            html,h=menu_row(r, k==focus, MENU_PAD, yy, iw); o.append(html); yy+=h; k+=1
        o.append("</div>"); return "".join(o), fit, None
    win=menu_window(heights, fit['rows'], first, focus)
    vy=float(C.fl(vt+(fit['rows']-win['height'])/2)); vh=win['height']; a,b=win['above'],win['below']
    stops=(f"{C.FADE_CLEAR} 0,{C.FADE_OPAQUE} {a}px," if a else f"{C.FADE_OPAQUE} 0,")+(f"{C.FADE_OPAQUE} {vh-b}px,{C.FADE_CLEAR} {vh}px" if b else f"{C.FADE_OPAQUE} {vh}px")
    o.append(f"<div class=a style='left:0;top:{vy}px;width:{pw}px;height:{vh}px;overflow:hidden;-webkit-mask-image:linear-gradient(180deg,{stops})'>")
    yy=-win['offset']
    for j,r in enumerate(items):
        html,h=menu_row(r, j==focus, MENU_PAD, yy, iw); o.append(html); yy+=h
    o.append("</div></div>")
    return "".join(o), fit, win
def scroll_panel(header,rows,focus,first):
    return panel(header,rows,focus,back=True,first=first)

def calendar_picker(level, shown, focus, *, locale=Locale("en")):
    locale = Locale.parse(locale)
    colors = C.COLORS["calendar"]
    layout = C.P["calendar"]
    day_gap = C.TOK["calendar_picker_cell_gap"]
    y = layout["header_top"] + C.TAB_H + C.G_S
    direction = "rtl" if locale.character_order == "right-to-left" else "ltr"

    def pill(label, margin):
        return (f"<div class=t style='margin:{margin};height:{C.TAB_H}px;line-height:{C.TAB_H}px;"
                f"padding:0 {C.G_M}px;border-radius:{C.TAB_H/2}px;text-align:center;white-space:nowrap;"
                f"{C.pill_style()};color:{C.WHITE}'>{C.E(label)}</div>")

    def cell(label, key, *, dim=False, origin=False, today=False, release=False):
        origin_fill = f"background:{C.rgba(C.WHITE, colors['picker_origin_alpha'])};" if origin else ""
        look = C.pill_style(today, key == focus) if today or key == focus else ""
        ink = f"color:{C.ACC['text']};" if release else ""
        return (f"<div class=t style='height:{C.TAB_H}px;line-height:{C.TAB_H}px;text-align:center;"
                f"border-radius:{C.TAB_H/2}px;white-space:nowrap;opacity:{colors['picker_dim_alpha'] if dim else 1};"
                f"{look}{origin_fill}{ink}font-weight:600'>{C.E(label)}</div>")

    if level == "days":
        heading = format_skeleton("yMMMM", shown, locale=locale)
        weeks = Calendar().monthdatescalendar(shown.year, shown.month)
        weekdays = "".join(f"<div>{C.E(format_date(day, 'cccccc', locale=locale))}</div>" for day in weeks[0])
        columns = f"repeat(7,{C.TOK['calendar_picker_cell_width']}px)"
        body = (f"<div class=cap style='display:grid;grid-template-columns:{columns};gap:{day_gap}px;"
                f"margin-top:{day_gap}px;text-align:center;color:{C.SECONDARY}'>{weekdays}</div>")
        cells = "".join(
            cell(format_date(day, "d", locale=locale), day, dim=day.month != shown.month,
                 today=day == PAGES.CALENDAR_TODAY, release=day.month == shown.month and day in PAGES.CALENDAR_RELEASE_DAYS)
            for week in weeks for day in week
        )
        gap = day_gap
    else:
        body = ""
        columns = "repeat(3, 1fr)"
        gap = C.G_S
        if level == "months":
            heading = format_date(shown, "y", locale=locale)
            cells = "".join(cell(format_date(shown.replace(month=month, day=1), "LLL", locale=locale), month,
                                 origin=month == shown.month) for month in range(1, 13))
        else:
            decade = shown.year // 10 * 10
            heading = f"{decade} – {decade + 9}"
            cells = "".join(cell(str(year), year, dim=not decade <= year <= decade + 9, origin=year == shown.year)
                            for year in range(decade - 1, decade + 11))

    grid = (f"<div style='display:grid;grid-template-columns:{columns};gap:{gap}px;margin-top:{C.G_S}px'>"
            f"{cells}</div>")
    return (f"<div class=a style='inset:0;background:{C.fill('scrim.menu')}'></div>"
            f"<div class=a dir='{direction}' style='inset-inline-start:{C.L}px;top:{y}px;width:{layout['picker_width']}px;"
            f"padding:{C.G_S}px;background:{C.color('surface.panel')};border-radius:{C.TOK['radius']['panel']}px;"
            f"box-shadow:{FLOATING_SHADOW}'>"
            f"<div style='display:flex;justify-content:center'>{pill(heading, '0')}</div>"
            f"{body}{grid}{pill('Today', f'{C.G_S}px 0 0')}</div>")


def main():
    background = base()
    body = (
        f"<div class=t style='margin-top:{C.G_S}px;color:{C.QUATERNARY}'>{C.DOT.join(map(C.E, C.MOVIE['meta'][:3]))}</div>"
    )
    if tagline := C.MOVIE.get("tagline"):
        body += f"<div class=t style='margin-top:{C.G_M}px;font-style:italic;color:{C.SECONDARY}'>{C.E(tagline)}</div>"
    body += f"<div class=t style='margin-top:{C.G_S}px;color:{C.WHITE};text-align:left'>{C.E(C.MOVIE['synopsis'])}</div>"
    page(background + dialog(C.MOVIE["title"], body, [("Close", "")]), "o-reader")

    more = C.sample("more_rows", [
        ("Audio", "Stereo", "chev"), ("Subtitles", "Off", "chev"), ("Quality", "1080p · HD", "chev"),
        None, ("Mark as watched", "", ""), ("Add to collection", "", ""),
    ])
    audio = C.sample("audio_rows", [
        ("Track 1", "EAC3 5.1", "check"), ("Track 2", "EAC3 5.1", ""),
        ("Track 3", "AAC 2.0", ""), ("Track 4", "AC3 5.1", ""), None, ("Original language", "", ""),
    ])
    subtitles = C.sample("subtitles_rows", [
        ("Off", "", "check"), ("Track 1", "SRT", ""), ("Track 2", "SRT · SDH", ""),
        ("Track 3", "SRT", ""), ("Track 4", "SRT", ""), None, ("Subtitle style", "", "chev"),
    ])
    numbers={}
    for name_, (html, fit, win) in {"o-more": panel("More", more), "o-audio": panel("Audio", audio, focus=1, back=True),
                                    "o-subs": panel("Subtitles", subtitles, back=True)}.items():
        page(background + html, name_); numbers[name_]={'top':C.IB['buttons'][1]-fit['height'],**fit}

    body = f"<div class=t style='margin-top:{C.G_S}px;color:{C.TERTIARY}'>You'll need your server address and password to sign in again on this Xbox.</div>"
    page(background + dialog(C.sample("signout_title", "Sign out?"), body, [("Cancel", ""), ("Sign Out", "danger")]), "o-signout")

    # Back on Home (owner 12-08, deviation: no official app confirms): Stay is focused first; Back = Stay.
    home_background = "".join(C.home(False)).replace(" ring", "")
    body = f"<div class=t style='margin-top:{C.G_S}px;color:{C.TERTIARY}'>Are you sure you want to leave the app?</div>"
    page(home_background + dialog("Leave Bale?", body, [("Stay", ""), ("Leave", "")]), "o-leave")

    tracks = C.sample("long_subtitles", [("Off", "", "check")] + [(f"Track {i}", "SRT", "") for i in range(1, 14)])
    for name_, focus, first in (("o-subs-long-top", 0, 0), ("o-subs-long-mid", 7, 5)):
        html, fit, win = scroll_panel("Subtitles", tracks, focus, first)
        page(background + html, name_); numbers[name_]={'top':C.IB['buttons'][1]-fit['height'],**fit,'window':win}
    calendar_background = PAGES.calendar_day(PAGES.CALENDAR_TODAY, focus="month")
    for level, focus in (("days", date(2026, 12, 9)), ("months", 3), ("years", 2029)):
        picker = calendar_picker(level, PAGES.CALENDAR_TODAY, focus)
        page(calendar_background + picker, f"o-calendar-picker-{level}")
    print(json.dumps({'platform':C.name,'rows':[ROW1,ROW2],'menus':numbers}))


if __name__ == "__main__":
    main()
