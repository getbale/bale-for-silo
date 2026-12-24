using Bale.Core;
using Bale.Core.Detail;
using Bale.Core.Profiles;
using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary>What decides the tracks nobody picked, for a title's page and for a start that no page chose the tracks of.</summary>
internal static class AutoTrackPolicy
{
    /// <summary>The console's own settings, while the viewer's can't be read.</summary>
    public static AutoTracks Unread => For(language: null, subtitles: null);

    /// <summary>
    /// The audio language, for a file whose track the server didn't choose, and the subtitle settings, both as the server
    /// resolves them, else the profile's own fields. Without the profile the rest still counts; a failed read of the subtitle
    /// settings is thrown.
    /// </summary>
    /// <param name="profileFailed">Is told why the profile couldn't be read.</param>
    public static async Task<AutoTracks> ReadAsync(SiloClient client, Action<Exception> profileFailed, CancellationToken cancellation = default)
    {
        if (client.ProfileId is not { } profileId) return Unread;
        var preferences = client.SubtitleSettings.ReadPreferencesAsync(cancellation);
        Profile? profile = null;
        try { profile = (await client.GetProfilesAsync(cancellation)).FirstOrDefault(item => item.Id == profileId); }
        catch (Exception ex) when (!cancellation.IsCancellationRequested) { profileFailed(ex); }
        var language = client.Settings.AudioLanguage is { Known: true } resolved ? resolved.Language : profile?.Language;
        return For(language, SubtitlePreferences.AutoContextFor(await preferences, profile));
    }

    private static AutoTracks For(string? language, SubtitleAutoContext? subtitles) =>
        new(string.IsNullOrWhiteSpace(language) ? null : language.Trim(), subtitles, XboxAudioCapabilities.Current);
}
