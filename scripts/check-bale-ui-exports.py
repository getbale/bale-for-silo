#!/usr/bin/env python3
"""Check the exports for Bale's pages (`bale_ui_*`, `bale_app_*`) and player (`bale_player_*`) of bale_native.dll in an Xbox MSIX."""

import argparse
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
from zipfile import ZipFile


REQUIRED = frozenset("""
    bale_app_create
    bale_app_free
    bale_app_open
    bale_app_over_shell
    bale_app_overlays_ask
    bale_app_overlays_key
    bale_app_overlays_open
    bale_app_tell
    bale_app_title
    bale_player_accepts_system_toggle
    bale_player_back
    bale_player_begin_attempt
    bale_player_close
    bale_player_figures
    bale_player_key
    bale_player_key_in_layer
    bale_player_next_title
    bale_player_open
    bale_player_open_layer
    bale_player_outputs
    bale_player_quality_notice
    bale_player_quality_pill
    bale_player_resize
    bale_player_shows
    bale_player_subtitles_name
    bale_player_take_plan
    bale_player_tell
    bale_player_tick
    bale_player_tracks
    bale_ui_abi_version
    bale_ui_artwork_pending
    bale_ui_bar_close
    bale_ui_bar_open
    bale_ui_bar_resize
    bale_ui_bar_set
    bale_ui_bar_tab_center
    bale_ui_bar_toast_room
    bale_ui_close
    bale_ui_detail_focus_action
    bale_ui_focus
    bale_ui_free
    bale_ui_key
    bale_ui_menu_close
    bale_ui_menu_open
    bale_ui_menu_resize
    bale_ui_menu_set
    bale_ui_pieces_close
    bale_ui_pieces_open
    bale_ui_pieces_resize
    bale_ui_pieces_set
    bale_ui_player_focus
    bale_ui_player_measure
    bale_ui_player_open
    bale_ui_player_overlay
    bale_ui_player_progress
    bale_ui_player_set
    bale_ui_player_shelf
    bale_ui_player_shelf_picture
    bale_ui_player_show
    bale_ui_resize
    bale_ui_resume
    bale_ui_return_slot
    bale_ui_set_accent
    bale_ui_subtitles_begin_play
    bale_ui_subtitles_captions
    bale_ui_subtitles_clear
    bale_ui_subtitles_clock
    bale_ui_subtitles_close
    bale_ui_subtitles_close_mount
    bale_ui_subtitles_cover
    bale_ui_subtitles_drop_layer
    bale_ui_subtitles_found_streams
    bale_ui_subtitles_layout
    bale_ui_subtitles_open
    bale_ui_subtitles_open_captions
    bale_ui_subtitles_opened
    bale_ui_subtitles_pick
    bale_ui_subtitles_settle_pick
    bale_ui_subtitles_start
    bale_ui_subtitles_step
    bale_ui_subtitles_style
    bale_ui_surface_close
    bale_ui_surface_open
    bale_ui_surface_set
    bale_ui_suspend
""".split())

DEBUG_ONLY = frozenset("""
    bale_app_describe
    bale_app_fail_next_call
    bale_app_overlays_describe
    bale_player_debug_do
    bale_player_debug_pane
    bale_player_debug_plan
    bale_player_debug_read
    bale_player_debug_title
    bale_ui_open
    bale_ui_shell_memory
    bale_ui_stats
    bale_ui_subtitles_captions_report
    bale_ui_subtitles_load
    bale_ui_subtitles_report
    bale_ui_trueline
""".split())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    parser.add_argument("--debug-probes", action="store_true")
    parser.add_argument("--built-dll", type=Path, help="also verify that the packaged DLL matches this file")
    parser.add_argument("--dumpbin", type=Path, help="use Visual Studio dumpbin instead of objdump")
    args = parser.parse_args()

    with TemporaryDirectory() as directory, ZipFile(args.package) as package:
        dll = Path(directory) / "bale_native.dll"
        try:
            contents = package.read(dll.name)
        except KeyError:
            parser.exit(1, "bale_native.dll is missing from the MSIX\n")
        if args.built_dll and contents != args.built_dll.read_bytes():
            parser.exit(1, "The MSIX must contain the built bale_native.dll unchanged\n")
        dll.write_bytes(contents)
        if args.dumpbin:
            command = [args.dumpbin, "/exports", dll]
            pattern = r"^\s*\d+\s+[0-9A-Fa-f]+\s+[0-9A-Fa-f]+\s+(\w+)\b"
        else:
            command = ["objdump", "-p", dll]
            pattern = r"^[ 	]*\[\s*\d+\]\s+(?:\+base\[\s*\d+\]\s+[0-9A-Fa-f]+\s+)?(\w+)[ 	]*$"
        output = subprocess.check_output(command, text=True)
        # The rest are bale-core's (.github/workflows/ci.yml checks those).
        actual = {name for name in re.findall(pattern, output, re.MULTILINE) if name.startswith(("bale_app_", "bale_player_", "bale_ui_"))}

    expected = REQUIRED | DEBUG_ONLY if args.debug_probes else REQUIRED
    if actual != expected:
        parser.exit(1, f"bale_native.dll export mismatch\nMissing: {sorted(expected - actual)}\n"
                       f"Unexpected: {sorted(actual - expected)}\n")
    print(f"Packaged bale_native.dll has all {len(expected)} expected exports for pages and the player")


if __name__ == "__main__":
    main()
