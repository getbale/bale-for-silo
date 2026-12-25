using Bale.Core.Connection;
using Bale.Core.Settings;

namespace Bale.Xbox;

internal static class SettingsTextV2
{
    internal const string Title = "Settings";
    internal const string Account = "Account";
    internal const string Playback = "Playback";
    internal const string Audio = "Audio";
    internal const string Subtitles = "Subtitles";
    internal const string Appearance = "Appearance";
    internal const string About = "About";
    internal const string Server = "Server name and address";
    internal const string Accounts = "Accounts";
    internal const string Profile = "Profile";
    internal const string ProfileLaunch = "Profile at launch";
    internal const string SignOut = "Sign out";
    internal const string Quality = "Quality";
    internal const string BufferingQuality = "Buffering quality";
    internal const string ResetSpeed = "Reset learned connection speed";
    internal const string SpeedResetResult = "Learned connection speed cleared.";
    internal const string Connection = "Connection";
    internal const string TestSpeed = "Test speed";
    internal const string Video = "Video";
    internal const string HardwareDecoding = "Hardware decoding";
    internal const string SdrBrightness = "SDR brightness";
    internal const string Episodes = "Episodes";
    internal const string NextEpisode = NextEpisodeChoices.Title;
    internal const string NextUp = "Next up prompt";
    internal const string SkipIntros = "Skip intros";
    internal const string SkipCredits = "Skip credits";
    internal const string AudioLanguage = "Audio language";
    internal const string SubtitleMode = "When to show subtitles";
    internal const string SubtitleLanguage = "Subtitle language";
    internal const string ForcedSubtitles = "Forced subtitles";
    internal const string Look = "Look";
    internal const string XboxCaptions = "Use Xbox caption settings";
    internal const string DeviceOnly = "Keep look on this Xbox only";
    internal const string FontSize = "Font size";
    internal const string Font = "Font";
    internal const string Colour = "Colour";
    internal const string Opacity = "Opacity";
    internal const string Outline = "Outline";
    internal const string OutlineColour = "Outline colour";
    internal const string BackgroundStyle = "Background style";
    internal const string BackgroundOpacity = "Background opacity";
    internal const string BackgroundColour = "Background colour";
    internal const string Position = "Position";
    internal const string ResetLook = "Reset look";
    internal const string Accent = "Accent colour";
    internal const string ServerAccent = "Server";
    internal const string ServerAccentHint = "Server · your server’s colour";
    internal const string Custom = "Custom";
    internal const string CustomAccent = "Custom accent";
    internal const string CustomAccentHint = "Left and Right change the colour, Up and Down the shade";
    internal const string AccentSaveError = "Bale couldn’t save the accent colour on this Xbox. Try again.";
    internal const string HomeSections = "Home sections";
    internal const string TopMenu = "Top menu";
    internal const string Audiobooks = "Show audiobooks";
    internal const string Version = "App version";
    internal const string Privacy = "Privacy policy";
    internal const string Licences = "Licences";
    internal const string On = "On";
    internal const string Off = "Off";
    internal const string ProfileSetting = "Profile setting";
    internal const string Sample = "Subtitles will look like this";
    internal const string CaptionLock = "Turn off Use Xbox caption settings to adjust Bale’s subtitle look.";
    internal const string NextUpLock = "Locked while Next episode is Off: no prompt appears then. Set it to Auto-play or Ask to choose the time.";
    internal const string ChoiceHint = "Back closes without a change";

    /// <param name="offersOff">The server has the choice; without it the text doesn't name it.</param>
    internal static string NextEpisodeDescription(bool offersOff) =>
        "Choose what happens when an episode ends. Auto-play starts the next one after a countdown, "
        + (offersOff ? "Ask waits for you, Off closes the player." : "Ask waits for you.");

    /// <param name="offersOriginal">The server has the choice; without it the text doesn't name it.</param>
    internal static string AudioLanguageDescription(bool offersOriginal) =>
        "Play audio in this language when the title has it." + (offersOriginal ? " Original language plays each title in the language it was made in." : "");

    internal static string Description(string row) => row switch
    {
        Server => "Shows the name and address of the server Bale is connected to.",
        Accounts => "Manage saved accounts and servers, or sign in to another one.",
        Profile => "Switch to another profile on the current account.",
        ProfileLaunch => "Choose whether Bale opens the last profile automatically or asks you to pick one at launch.",
        SignOut => AccountsSettings.AccountDescription,
        BufferingQuality => "Choose when Bale asks the server for a lower quality stream if playback keeps pausing to buffer.",
        ResetSpeed => "Clear the connection speed the server learned from past playback so it can learn it again.",
        TestSpeed => "Measure the connection speed between this Xbox and the server. The result appears below.",
        HardwareDecoding => "On uses the usual decoder selection. 4K Only prefers software decoding for supported video at 1080p or below.",
        SdrBrightness => "Adjust how bright HDR video looks on an SDR TV. Default uses a reference white of 100 nits.",
        NextUp => "Choose how early the Next up prompt appears near the end of an episode.",
        SkipIntros => "Choose whether Bale skips an intro automatically, offers a skip button, or plays it through.",
        SkipCredits => "On skips marked credits automatically. Off plays them through.",
        SubtitleMode => "Choose when to show subtitles. Auto can show them when the audio language differs from your preferred subtitle language.",
        SubtitleLanguage => "Prefer subtitles in this language when a matching track is available.",
        ForcedSubtitles => "Show tracks marked as forced for foreign-language dialogue or on-screen text when available.",
        XboxCaptions => "Use this Xbox’s Closed captions style from Accessibility settings.",
        DeviceOnly => "On keeps this subtitle look on this Xbox. Off uses the look saved to your profile.",
        FontSize => "Change how large subtitles appear during playback.",
        Font => "Choose the typeface Bale uses for subtitles.",
        Colour => "Choose the colour of the subtitle text.",
        Opacity => "Change how solid the subtitle text looks. Lower values let more of the picture show through.",
        Outline => "Draw a border around subtitle letters to make them easier to read against the picture.",
        OutlineColour => "Choose the colour of the border around subtitle letters.",
        BackgroundStyle => "Choose whether Bale draws a box, an outline, or no background for subtitles.",
        BackgroundOpacity => "Change how solid the subtitle background looks when the Box style is selected.",
        BackgroundColour => "Choose the colour behind subtitles when the Box style is selected.",
        Position => "Place subtitles at the top, lower third, or bottom of the picture.",
        ResetLook => "Restore the default subtitle look for the current profile or this Xbox, depending on where the look is saved.",
        Accent => "Choose the colour that marks selections and progress for this profile on this Xbox. Server follows your server’s colour.",
        HomeSections => "Reorder, hide, and add rows on Home. Saved on the server for this profile, on every device.",
        Audiobooks => "Show an Audiobooks tab in the top menu when your server has an audiobook library.",
        Version => "Shows the version of Bale installed on this Xbox.",
        Privacy => "Open a link to the privacy policy you can read on another device.",
        Licences => "Open a link to Bale’s source code and to the licences for bundled software.",
        _ => throw new ArgumentOutOfRangeException(nameof(row), row, "Unknown Settings row."),
    };
}
