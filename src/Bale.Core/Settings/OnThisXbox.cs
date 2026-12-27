using Bale.Core.Playback;

namespace Bale.Core.Settings;

/// <summary>What Settings shows and this Xbox keeps itself, or finds out itself (native/bale-app's host/on_this_xbox.rs).</summary>
/// <param name="ServerName">The server's own name, or that of its address.</param>
/// <param name="Username">The account's name as the server last gave it.</param>
/// <param name="SavedUsername">The same as it was saved with the sign-in.</param>
/// <param name="XboxCaptions">The console's caption settings, when subtitles follow them; null when they can't be read.</param>
/// <param name="BufferingQuality">The mode this profile had the last time the server gave it.</param>
/// <param name="Accent">The viewer's own; null: the server's.</param>
/// <param name="ServerAccent">Bale's when the server has none.</param>
public sealed record OnThisXbox(string ServerName, string ServerAddress, string AppVersion, string? ProfileName, string? Username,
    string? SavedUsername, bool OpensLastProfile, string HardwareDecoding, int SdrWhiteNits, bool UsesXboxCaptions,
    SystemCaptionStyle? XboxCaptions, BufferingQualityMode? BufferingQuality, string? Accent, string ServerAccent, ServerConnection Connection);

/// <summary>What is known of the connection to the server.</summary>
/// <param name="State">Null: not read yet.</param>
/// <param name="Offered">The server measures the speed.</param>
/// <param name="IsTesting">The viewer's test is running.</param>
public sealed record ServerConnection(ConnectionStateV2? State, bool Offered, bool Metered, bool IsTesting);
