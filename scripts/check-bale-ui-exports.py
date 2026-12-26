#!/usr/bin/env python3
"""Check the exports for Bale's pages (`bale_ui_*`, `bale_app_*`) of bale_native.dll inside a debug or release Xbox MSIX."""

import argparse
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
from zipfile import ZipFile


REQUIRED = frozenset("""
    bale_app_free
    bale_app_grid_create
    bale_app_menu_card
    bale_app_open
    bale_app_tell
    bale_ui_abi_version
    bale_ui_artwork_pending
    bale_ui_bar_close
    bale_ui_bar_open
    bale_ui_bar_resize
    bale_ui_bar_set
    bale_ui_bar_tab_center
    bale_ui_bar_toast_room
    bale_ui_calendar_day
    bale_ui_calendar_focus
    bale_ui_calendar_open
    bale_ui_calendar_picker
    bale_ui_calendar_picture
    bale_ui_calendar_set
    bale_ui_close
    bale_ui_detail_action_rect
    bale_ui_detail_focus_action
    bale_ui_detail_open
    bale_ui_detail_picture
    bale_ui_detail_set
    bale_ui_detail_set_state
    bale_ui_detail_set_top
    bale_ui_dialog_close
    bale_ui_dialog_focus
    bale_ui_dialog_key
    bale_ui_dialog_open
    bale_ui_dialog_power
    bale_ui_dialog_resize
    bale_ui_dialog_set
    bale_ui_field_events
    bale_ui_field_focus
    bale_ui_field_keyboard
    bale_ui_field_set
    bale_ui_field_text
    bale_ui_focus
    bale_ui_free
    bale_ui_grid_focus_control
    bale_ui_grid_focus_item
    bale_ui_grid_focus_person
    bale_ui_grid_open
    bale_ui_grid_picture
    bale_ui_grid_set_action
    bale_ui_grid_set_card
    bale_ui_grid_set_header
    bale_ui_grid_set_items
    bale_ui_grid_set_more
    bale_ui_grid_set_people
    bale_ui_grid_set_person
    bale_ui_grid_set_state
    bale_ui_home_sections_focus
    bale_ui_home_sections_open
    bale_ui_home_sections_picture
    bale_ui_home_sections_set
    bale_ui_key
    bale_ui_landing_focus_card
    bale_ui_landing_focused_art
    bale_ui_landing_open
    bale_ui_landing_picture
    bale_ui_landing_set_hero
    bale_ui_landing_set_rows
    bale_ui_landing_set_state
    bale_ui_menu_close
    bale_ui_menu_open
    bale_ui_menu_resize
    bale_ui_menu_set
    bale_ui_panel_close
    bale_ui_panel_focus
    bale_ui_panel_key
    bale_ui_panel_open
    bale_ui_panel_power
    bale_ui_panel_resize
    bale_ui_panel_set
    bale_ui_panel_update
    bale_ui_pictures_focus
    bale_ui_pictures_open
    bale_ui_pictures_picture
    bale_ui_pictures_set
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
    bale_ui_profiles_focus
    bale_ui_profiles_open
    bale_ui_profiles_picture
    bale_ui_profiles_set
    bale_ui_resize
    bale_ui_resume
    bale_ui_return_slot
    bale_ui_set_accent
    bale_ui_settings_accent
    bale_ui_settings_accent_back
    bale_ui_settings_choice
    bale_ui_settings_choice_close
    bale_ui_settings_focus
    bale_ui_settings_open
    bale_ui_settings_set
    bale_ui_signin_choice
    bale_ui_signin_choice_close
    bale_ui_signin_focus
    bale_ui_signin_keyboard
    bale_ui_signin_open
    bale_ui_signin_set
    bale_ui_surface_close
    bale_ui_surface_open
    bale_ui_surface_set
    bale_ui_toast_clear
    bale_ui_toast_close
    bale_ui_toast_open
    bale_ui_toast_show
    bale_ui_suspend
""".split())

DEBUG_ONLY = frozenset("""
    bale_app_describe
    bale_app_fail_next_read
    bale_ui_dialog_stats
    bale_ui_open
    bale_ui_panel_stats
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
        actual = {name for name in re.findall(pattern, output, re.MULTILINE) if name.startswith(("bale_app_", "bale_ui_"))}

    expected = REQUIRED | DEBUG_ONLY if args.debug_probes else REQUIRED
    if actual != expected:
        parser.exit(1, f"bale_native.dll export mismatch\nMissing: {sorted(expected - actual)}\n"
                       f"Unexpected: {sorted(actual - expected)}\n")
    print(f"Packaged bale_native.dll has all {len(expected)} expected exports for pages")


if __name__ == "__main__":
    main()
