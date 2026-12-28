namespace Bale.Core.Settings;

/// <summary>What Settings shows and only the host finds out (native/bale-app's host/on_this_xbox.rs).</summary>
/// <param name="XboxCaptions">The console's caption settings, when subtitles follow them; null when they can't be read.</param>
/// <param name="BufferingQuality">The mode this profile had the last time the server gave it.</param>
/// <param name="Accent">The viewer's own; null: the server's.</param>
/// <param name="ServerAccent">Bale's when the server has none.</param>
public sealed record OnThisXbox(string AppVersion, bool OpensLastProfile, string HardwareDecoding, int SdrWhiteNits, bool UsesXboxCaptions,
    SystemCaptionStyle? XboxCaptions, BufferingQualityMode? BufferingQuality, string? Accent, string ServerAccent);
