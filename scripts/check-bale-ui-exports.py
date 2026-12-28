#!/usr/bin/env python3
"""Check the exports for Bale's pages (`bale_ui_*`, `bale_app_*`), player (`bale_player_*`), films (`bale_film_*`), what the console can do (`bale_console_*`) and the debug server (`bale_debug_*`) of bale_native.dll in an Xbox MSIX."""

import argparse
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
from zipfile import ZipFile


REQUIRED = frozenset("""
    bale_app_log_write
    bale_app_overlays_ask
    bale_app_overlays_open
    bale_app_tell
    bale_app_window_answer
    bale_app_window_back
    bale_app_window_drops_key
    bale_app_window_focus
    bale_app_window_is_away
    bale_app_window_key
    bale_app_window_open
    bale_app_window_open_again
    bale_app_window_player
    bale_app_window_pressed
    bale_app_window_size
    bale_app_window_system
    bale_app_window_tell
    bale_console_begin
    bale_console_launched
    bale_console_read
    bale_film_resize
    bale_player_answer
    bale_player_focus
    bale_player_key
    bale_player_key_in_layer
    bale_player_left
    bale_player_loaded
    bale_player_open
    bale_player_open_error
    bale_player_open_layer
    bale_player_page_resized
    bale_player_resize
    bale_player_resize_error
    bale_player_resize_subtitles
    bale_player_resume
    bale_player_show_film
    bale_player_suspend
    bale_ui_abi_version
    bale_ui_close
    bale_ui_detail_focus_action
    bale_ui_focus
    bale_ui_free
    bale_ui_key
    bale_ui_resize
    bale_ui_resume
    bale_ui_suspend
""".split())

DEBUG_ONLY = frozenset("""
    bale_app_describe
    bale_app_fail_next_call
    bale_app_fail_opens
    bale_app_log_lines
    bale_app_overlays_describe
    bale_app_shell_fail
    bale_app_shell_stats
    bale_app_window_describe
    bale_app_window_test_connection
    bale_debug_server_answer
    bale_debug_server_note
    bale_debug_server_note_back
    bale_debug_server_start
    bale_film_clock
    bale_film_figures
    bale_film_file_length
    bale_film_read_bytes
    bale_player_debug_command
    bale_player_debug_do
    bale_player_debug_pane
    bale_player_debug_prepare
    bale_player_debug_probed
    bale_player_debug_read
    bale_player_debug_refused
    bale_player_debug_rows
    bale_player_debug_settings
    bale_player_debug_subtitles
    bale_ui_open
    bale_ui_shell_memory
    bale_ui_stats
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
        actual = {name for name in re.findall(pattern, output, re.MULTILINE) if name.startswith(("bale_app_", "bale_console_", "bale_debug_", "bale_film_", "bale_player_", "bale_ui_"))}

    expected = REQUIRED | DEBUG_ONLY if args.debug_probes else REQUIRED
    if actual != expected:
        parser.exit(1, f"bale_native.dll export mismatch\nMissing: {sorted(expected - actual)}\n"
                       f"Unexpected: {sorted(actual - expected)}\n")
    print(f"Packaged bale_native.dll has all {len(expected)} expected exports for pages and the player")


if __name__ == "__main__":
    main()
