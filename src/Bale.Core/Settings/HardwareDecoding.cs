namespace Bale.Core.Settings;

/// <summary>
/// A device-local Bale deviation, owner-approved 2026-11-30 (option renamed to "4K Only" on 2026-12-01;
/// stored value stays "above_1080p" for compatibility). Neither TvSettingsScreen.kt nor TVPlaybackSettingsView.swift
/// has a decoder preference. Never a profile/server preference.
/// </summary>
public static class HardwareDecoding
{
    public const string On = "on";
    public const string Above1080p = "above_1080p";

    /// <summary>Missing, unknown or wrongly typed stored values keep today's decoder policy.</summary>
    public static string FromStored(string? value) => value == Above1080p ? Above1080p : On;
}
