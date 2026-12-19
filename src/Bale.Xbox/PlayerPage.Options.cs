using Bale.Core.Detail;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.System;
using Windows.UI;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

public sealed partial class PlayerPage
{
    private PlaybackOptionsTab _optionsTab = PlaybackOptionsTab.Info;
    private IReadOnlyList<PlaybackOptionsTab> _optionsTabs = (PlaybackOptionsTab[])[PlaybackOptionsTab.Info, PlaybackOptionsTab.Video];
    private IReadOnlyList<PlaybackTrackRow> _audioRows = [];
    private IReadOnlyList<PlaybackTrackRow> _subtitleRows = [];
    private bool OptionsOpen => _rustShelfOpen;
    private int _shelfItem = -1;

    private string _shelfOpener = "options";

    private void OpenOptions() => OpenOptions(PlaybackOptionsTab.Info, "options");

    private void OpenOptions(PlaybackOptionsTab tab, string opener)
    {
        if (!_active || _leaving || _attempt is not { Plan: not null } attempt || !EnsureRustPlayer(retry: true)) return;
        _overlayFocus = OverlayFocus.None;
        _scrub.Cancel();
        _controls.Hide();
        HideTransport();
        FillTracks();
        var stats = RefreshHudStats(attempt, sampleBandwidth: false).OfficialSections();
        _optionsTabs = PlaybackOptionsTabs.Visible(stats.Count > 0, PlaybackOptionsTabs.TrackCount(_audioRows),
            tab == PlaybackOptionsTab.Subtitles ? _subtitleRows.Count : PlaybackOptionsTabs.TrackCount(_subtitleRows),
            PlayingChapters().Count);
        _shelfOpener = opener;
        _optionsTab = tab;
        _shelfItem = -1;
        if (ShelfTracks is not null) OnRustShelfKey(ShelfKey.Down);
        try { StartRustShelf(); }
        catch (Exception ex) { FailOptions(ex); }
        UpdateBufferingLook();
    }

    private void CloseOptions()
    {
        if (!OptionsOpen) return;
        StopRustOptions();
        if (_active && !_leaving) ShowControls(_shelfOpener);
    }

    private IReadOnlyList<Bale.Core.Api.Models.VersionChapter> PlayingChapters()
    {
        if (_attempt is not { } attempt) return [];
        var fileId = attempt.Plan?.Source?.MediaFileId ?? attempt.Start?.FileId;
        return (attempt.Request.Detail.Versions.FirstOrDefault(version => version.FileId == fileId)?.Chapters ?? [])
            .Where(chapter => chapter.StartSeconds is { } start && double.IsFinite(start) && start >= 0)
            .OrderBy(chapter => chapter.StartSeconds).ToList();
    }

    private Bale.Core.Api.Models.AudioTrack? PlayingAudioTrack()
    {
        if (PlayingSelection(out var detail) is not { AudioIndex: { } index } selection || detail is null) return null;
        var tracks = detail.Versions.FirstOrDefault(version => version.FileId == selection.FileId)?.AudioTracks;
        return tracks is not null && index >= 0 && index < tracks.Count ? tracks[index] : null;
    }

    private IReadOnlyList<PlaybackTrackRow>? ShelfTracks => _optionsTab switch
    {
        PlaybackOptionsTab.Audio => _audioRows,
        PlaybackOptionsTab.Subtitles => _subtitleRows,
        _ => null,
    };

    private void ChooseShelfItem()
    {
        if (_shelfItem < 0) return;
        if (_optionsTab == PlaybackOptionsTab.Video) OnAutoPlayRowClick(this, new RoutedEventArgs());
        else if (_optionsTab == PlaybackOptionsTab.Chapters)
        {
            if (PlayingChapters().ElementAtOrDefault(_shelfItem)?.StartSeconds is not { } start) return;
            CloseOptions();
            QueueSeekTo(start);
        }
        else if (ShelfTracks?.ElementAtOrDefault(_shelfItem) is { IsEnabled: true } row)
            OnTrackRowClick(_optionsTab == PlaybackOptionsTab.Audio ? PlaybackSelectorKind.Audio : PlaybackSelectorKind.Subtitles, row.TrackIndex);
    }

    private void OnOptionsKeyDown(object sender, KeyRoutedEventArgs e)
    {
        try
        {
            var up = e.Key is VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp;
            var down = e.Key is VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown;
            var left = e.Key is VirtualKey.Left or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadLeftThumbstickLeft;
            var right = e.Key is VirtualKey.Right or VirtualKey.GamepadDPadRight or VirtualKey.GamepadLeftThumbstickRight;
            if (e.Key is VirtualKey.Enter or VirtualKey.Space or VirtualKey.GamepadA)
            {
                e.Handled = true;
                if (!e.KeyStatus.WasKeyDown) ChooseShelfItem();
            }
            else if (up || down || left || right)
            {
                e.Handled = true;
                OnRustShelfKey(up ? ShelfKey.Up : down ? ShelfKey.Down : left ? ShelfKey.Left : ShelfKey.Right);
            }
        }
        catch (Exception ex) { LogFailure("options input", ex); }
    }

    private void UpdateOptionsStats() => TickRustShelf();

    private IReadOnlyList<PlaybackTrackRow> PlayingTrackRows(PlaybackSelectorKind kind) =>
        PlaybackOptionsTabs.TrackRows(TrackOptions(kind));

    private void FillTracks()
    {
        _audioRows = PlayingTrackRows(PlaybackSelectorKind.Audio);
        _subtitleRows = PlayingTrackRows(PlaybackSelectorKind.Subtitles);
        if (ShelfTracks is { } rows && _shelfItem >= rows.Count) _shelfItem = -1;
        QueueRustOptions();
    }

    private void OnTrackRowClick(PlaybackSelectorKind kind, int trackIndex)
    {
        var rows = kind == PlaybackSelectorKind.Audio ? _audioRows : _subtitleRows;
        if (!rows.Any(row => row.TrackIndex == trackIndex && row.IsEnabled)) return;
        _ = SwitchTrackFromOptionsAsync(kind, trackIndex);
    }

    private async Task SwitchTrackFromOptionsAsync(PlaybackSelectorKind kind, int trackIndex)
    {
        try
        {
            // A subtitle row may be in-band closed captions, which the player draws itself (PlayerPage.Captions.cs).
            await (kind == PlaybackSelectorKind.Audio ? ChangeTracksAsync(trackIndex, null) : PickSubtitleAsync(trackIndex));
            if (OptionsOpen) FillTracks();
        }
        catch (Exception ex) { LogFailure("options track", ex); }
    }

    private void UpdateAutoPlayRow() => QueueRustOptions();

    /// <summary>TvPlayerHud.kt "Auto-play next": flips the setting for this device and the card on screen.</summary>
    private async void OnAutoPlayRowClick(object sender, RoutedEventArgs e)
    {
        if (!_active || _leaving || _attempt is not { } attempt) return;
#if DEBUG_SERVER
        if (attempt.DebugUrl is not null) return;
#endif
        var value = !_upNext.AutoPlay;
        ApplyAutoPlay(value);
        try { await attempt.Client.Settings.SetAutoPlayNextAsync(value); }
        catch (Exception ex)
        {
            LogFailure("auto-play write", ex);
            if (_active && ReferenceEquals(_attempt, attempt)) ApplyAutoPlay(!value);
        }
    }
}
