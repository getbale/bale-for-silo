#!/usr/bin/env python3
"""Check the exports for Bale's pages (`bale_ui_*`, `bale_app_*`), player (`bale_player_*`), films (`bale_film_*`) and what the console can do (`bale_console_*`) of bale_native.dll in an Xbox MSIX."""

import argparse
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
from zipfile import ZipFile


REQUIRED = frozenset("""
    bale_app_overlays_ask
    bale_app_overlays_open
    bale_app_tell
    bale_app_title
    bale_app_window_answer
    bale_app_window_back
    bale_app_window_colours
    bale_app_window_drops_key
    bale_app_window_film
    bale_app_window_focus
    bale_app_window_is_away
    bale_app_window_key
    bale_app_window_network_changed
    bale_app_window_open
    bale_app_window_open_again
    bale_app_window_player
    bale_app_window_pressed
    bale_app_window_size
    bale_app_window_system
    bale_app_window_tell
    bale_console_begin
    bale_console_is_known
    bale_console_launched
    bale_console_read
    bale_console_read_sound_output
    bale_console_wait
    bale_film_ask
    bale_film_choose_audio
    bale_film_close
    bale_film_create
    bale_film_figures
    bale_film_interrupt
    bale_film_now
    bale_film_open
    bale_film_play
    bale_film_read
    bale_film_reading
    bale_film_resize
    bale_film_seek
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
    bale_ui_close
    bale_ui_detail_focus_action
    bale_ui_focus
    bale_ui_free
    bale_ui_key
    bale_ui_resize
    bale_ui_resume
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
    bale_app_fail_opens
    bale_app_overlays_describe
    bale_app_shell_fail
    bale_app_shell_stats
    bale_app_window_describe
    bale_app_window_test_connection
    bale_film_file_length
    bale_film_read_bytes
    bale_film_read_file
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
        actual = {name for name in re.findall(pattern, output, re.MULTILINE) if name.startswith(("bale_app_", "bale_console_", "bale_film_", "bale_player_", "bale_ui_"))}

    expected = REQUIRED | DEBUG_ONLY if args.debug_probes else REQUIRED
    if actual != expected:
        parser.exit(1, f"bale_native.dll export mismatch\nMissing: {sorted(expected - actual)}\n"
                       f"Unexpected: {sorted(actual - expected)}\n")
    print(f"Packaged bale_native.dll has all {len(expected)} expected exports for pages and the player")


if __name__ == "__main__":
    main()
