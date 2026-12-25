namespace Bale.Core.Settings;

/// <summary>
/// Settings › Playback › Next episode (ui-pages B.2 item 8, behavior-spec PL-11): Auto-play, Ask or Off, over
/// <c>playback.auto_play_next</c> and <c>playback.next_up_enabled</c> (<see cref="PlaybackSettingsFeed.NextEpisode"/>).
/// </summary>
public static class NextEpisodeChoices
{
    /// <summary>The row and the picker title.</summary>
    public const string Title = "Next episode";

    /// <summary>The picker's order.</summary>
    public static IReadOnlyList<NextEpisodeMode> All { get; } = [NextEpisodeMode.AutoPlay, NextEpisodeMode.Ask, NextEpisodeMode.Off];

    public static string Label(NextEpisodeMode mode) => mode switch
    {
        NextEpisodeMode.AutoPlay => "Auto-play",
        NextEpisodeMode.Ask => "Ask",
        _ => "Off",
    };

    /// <summary>A mode's picker id; the server knows only the two settings behind it.</summary>
    public static string Id(NextEpisodeMode mode) => mode switch
    {
        NextEpisodeMode.AutoPlay => "auto",
        NextEpisodeMode.Ask => "ask",
        _ => "off",
    };

    /// <summary>The mode a picker id names; null for "Use profile setting".</summary>
    public static NextEpisodeMode? FromId(string id)
    {
        foreach (var mode in All)
        {
            if (Id(mode) == id) return mode;
        }
        return null;
    }

    /// <summary>
    /// "Use profile setting" leads and is checked while this device has no value of its own. Off is there only on a server
    /// that knows it.
    /// </summary>
    public static SettingsPickerModel Picker(NextEpisodeSetting setting) => new(Title,
        [SettingsChoice.UseProfile, .. All.Where(mode => mode != NextEpisodeMode.Off || setting.OffersOff)
            .Select(mode => new SettingsChoice(Id(mode), Label(mode)))],
        setting.DeviceOverride ? Id(setting.Mode) : SettingsChoice.UseProfileId);
}
