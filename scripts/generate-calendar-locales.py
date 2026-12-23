# /// script
# dependencies = ["babel==2.18.0"]
# ///
"""Import AGPL Silo Calendar copy and extract the mock's CLDR date patterns."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import re
from urllib.error import HTTPError, URLError
from urllib.request import urlopen
import xml.etree.ElementTree as ET

from babel import Locale, localedata
from babel.dates import get_day_names, get_month_names, tokenize_pattern

SERVER = "d55d6ea3bd0c26873d5a70eccf61a709665abe50"
ANDROID = "ecd342310d9a00334b6c642649294fdcb2b24cb3"
LANGUAGES = """ar bg ca cs da de el en es et fi fr he hi hr hu id it ja ko lt lv ms nb nl pl
pt-BR pt-PT ro ru sk sl sv th tr uk vi zh-Hans zh-Hant""".split()
KEYS = ["calendar_filter_following", "calendar_filter_trending", "calendar_filter_all",
        "calendar_today", "calendar_movie", "common_retry", "calendar_error_signedOut"]


def fetch(repo, revision, path):
    url = f"https://raw.githubusercontent.com/Silo-Server/{repo}/{revision}/{path}"
    for attempt in range(4):
        try:
            with urlopen(url, timeout=30) as response:
                return response.read()
        except URLError as error:
            if attempt == 3 or isinstance(error, HTTPError) and error.code < 500:
                raise


def copy(language):
    """The language's strings from Silo: its web file and its Android labels."""
    web = json.loads(fetch("silo-server", SERVER, f"web/src/locales/{language}.json"))
    directory = "values" if language == "en" else "values-" + language.replace("-", "-r")
    if language in {"zh-Hans", "zh-Hant"}:
        directory = "values-b+" + language.replace("-", "+")
    if language == "he":
        directory = "values-iw"
    if language == "id":
        directory = "values-in"
    try:
        android = ET.fromstring(fetch("silo-android", ANDROID,
            f"android-shared/src/androidMain/res/{directory}/strings_catalog.xml"))
        labels = {child.get("name"): child.text for child in android}
    except HTTPError as error:
        if error.code != 404:
            raise
        labels = {}
    return web, labels


def entry(language, web, labels):
    def text(key, field=""):
        """A web string, with its argument (if it has one) as {field}."""
        return "".join(node["value"] if node["type"] == 0 else "{" + field + "}" for node in web[f"web.calendar.{key}"])

    # Babel's languages share the data they inherit, and reading one can change it for the next (Hebrew's stand-alone
    # month names ended up in 22 others): each starts from fresh data, and they run one at a time.
    localedata._cache.clear()
    locale = Locale.parse(language, sep="-")
    skeletons = locale.datetime_skeletons
    empty_date = re.sub(r"E+|c+", "EEEE", (skeletons.get("MMMMEEEEd") or skeletons.get("MMMMEd") or skeletons.get("MMMEd") or locale.date_formats["full"]).pattern)
    empty_date = re.sub(r"(?<!M)MMM(?!M)", "MMMM", empty_date)

    def pattern(source):
        # Leave CLDR fields in braces so calendar_locale.rs can use the CLDR month names in context.
        return "".join(value.replace("{", "{{").replace("}", "}}") if kind == "chars"
                       else "{" + value[0] * value[1] + "}" for kind, value in tokenize_pattern(source))

    formats = [pattern(skeletons[key].pattern) for key in ("yMMM", "yMMMM", "d")]
    formats.append(pattern(empty_date))
    preferred_clock = locale.time_formats["short"].pattern
    hour = next(value[0] for kind, value in tokenize_pattern(preferred_clock)
                if kind == "field" and value[0] in "hHKk")
    skeleton = ("h" if hour in "hK" else "H") + "m"
    clock = skeletons.get(skeleton)
    formats.append(pattern(clock.pattern if clock else preferred_clock))
    months = [[get_month_names(width, context, locale)[month] for month in range(1, 13)]
              for width, context in [("abbreviated", "format"), ("wide", "format"),
                                     ("abbreviated", "stand-alone"), ("wide", "stand-alone")]]
    weekdays = [[get_day_names(width, "stand-alone", locale)[day] for day in range(7)]
                for width in ("short", "wide")]
    return [*(labels.get(key) or None for key in KEYS), text("event.badge.digital"), text("event.badge.physical"),
            text("event.season", "season"), text("nothingScheduledFor", "date"), *formats, *months, *weekdays]


FIELDS = """following trending all today movie retry signed_out digital physical season empty month_year
full_month_year day empty_date clock short_months full_months standalone_short_months standalone_full_months
short_weekdays full_weekdays""".split()
OPTIONAL = len(KEYS)  # The Android labels, which fall back to English.


def rust(value):
    if isinstance(value, list):
        return "[" + ", ".join(map(rust, value)) + "]"
    if any(ord(character) < 0x20 for character in value):
        raise ValueError("control character in a calendar string")  # JSON's escapes for these are not Rust's.
    return json.dumps(value, ensure_ascii=False)


def optional(value):
    return "None" if value is None else f"Some({rust(value)})"


def table(rows):
    """The Rust source of calendar_locale_table.rs for (language, values in FIELDS order) rows."""
    output = [
        "// Generated by scripts/generate-calendar-locales.py from Silo and CLDR.",
        "use crate::calendar_locale::CalendarCopy;",
        "",
        "#[rustfmt::skip]",
        f"pub static LOCALES: [(&str, CalendarCopy); {len(rows)}] = [",
    ]
    for language, values in rows:
        fields = ", ".join(f"{name}: {(optional if index < OPTIONAL else rust)(value)}"
                           for index, (name, value) in enumerate(zip(FIELDS, values, strict=True)))
        output.append(f'    ("{language}", CalendarCopy {{ {fields} }}),')
    output.append("];")
    return "\n".join(output) + "\n"


def main():
    with ThreadPoolExecutor(max_workers=8) as executor:
        copies = list(executor.map(copy, LANGUAGES))
    entries = [entry(language, *strings) for language, strings in zip(LANGUAGES, copies, strict=True)]
    target = Path(__file__).resolve().parents[1] / "native/bale-core/src/calendar_locale_table.rs"
    target.write_text(table(list(zip(LANGUAGES, entries, strict=True))), encoding="utf-8")


if __name__ == "__main__":
    main()
