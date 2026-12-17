using System.Globalization;
using System.Text;
using System.Text.Json;
using Bale.Core.Playback;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox;

/// <summary>
/// The Options shelf under rust-player (ui-components.md §B.3 item 5, decision 33): native/bale-ui draws it along the
/// bottom over the controls, which stay up with the Options disc focused. The XAML Options panel stays laid out and
/// invisible and keeps focus, keys and every action (the tabs and rows are its buttons); this sends Rust the model on
/// each change. Stats focus and paging live here (the grid has no XAML row). Cost: one small JSON per change, coalesced
/// to one a frame, and once a second while open (Stats values, "Ends at").
/// </summary>
public sealed partial class PlayerPage
{
    private bool _rustShelfOpen;
    private bool _rustShelfQueued;
    private string? _rustShelfSent;
    /// <summary>Focus is on the Stats grid (XAML focus stays on the Stats tab), and its page.</summary>
    private bool _shelfOnStats;
    private int _shelfStatsPage;
    private IReadOnlyList<(string Label, string Value)[]> _shelfStatsPages = [];
    private bool _shelfPicturesAsked;

    private void UpdateRustOptionsMode()
    {
        var wanted = OptionsOpen && RustPlayerSwitch.Enabled && _active && !_leaving;
        if (_rustShelfOpen == wanted) return;
        if (wanted) StartRustShelf();
        else StopRustOptions();
    }

    private void StartRustShelf()
    {
        if (!EnsureRustPlayer() || _rustControls is not { } rust || _rustControlsHost is not { } host
            || _attempt is not { Request.Detail: var detail }) return;
        _rustShelfOpen = true;
        _rustShelfSent = null;
        _shelfOnStats = false;
        _shelfStatsPage = 0;
        _shelfPicturesAsked = false;
        RefreshShelfStats();
        // The controls stay up under the shelf (title, timeline, buttons); the host takes no focus while it is open.
        ControlsEyebrow.Text = PlaybackControlsText.Eyebrow(detail) ?? string.Empty;
        ControlsEyebrow.Visibility = ControlsEyebrow.Text.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        ControlsTitle.Text = PlaybackControlsText.Title(detail);
        TransportControls.Opacity = 0;
        host.Visibility = Visibility.Visible;
        host.IsTabStop = false;
        SendRustPlayer();
        rust.ShowPlayer(true);
        UpdateControls(force: true);
        OptionsPanel.Opacity = 0;
        OptionsPanel.GotFocus += OnRustOptionsChanged;
        QueueRustOptions();
    }

    private void OnRustOptionsChanged(object? sender, object args) => QueueRustOptions();

    private void QueueRustOptions()
    {
        if (!_rustShelfOpen || _rustShelfQueued) return;
        _rustShelfQueued = true;
        CompositionTarget.Rendering += DrawRustShelf;
    }

    /// <summary>The shelf's readout pages (stream, health, display), read again once a second while open.</summary>
    private void RefreshShelfStats()
    {
        var media = _attempt?.Media;
#if DEBUG_SERVER
        var hdrOutput = DebugHdrOutput;
#else
        var hdrOutput = _attempt?.Plan is not { } plan ? null
            : media?.Route.ConsoleToneMap == true ? "SDR / console tone map"
            : DisplayHdrPolicy.RequiresHdr10(plan) ? "HDR10 HDMI" : "SDR / server tone map";
        if (hdrOutput is not null && _attempt?.Plan is { } activePlan && DolbyVision7Policy.RequiresBaseLayer(activePlan))
            hdrOutput += " · Dolby Vision 7 → HDR10 base layer";
#endif
        _shelfStatsPages = _hudStats.ShelfPages(new PlaybackStatsDisplay(DisplayHdrOutput.CurrentModeText(), hdrOutput,
            ToneMap: null, Engine: media?.Player?.Name, LateFrames: null));
        _shelfStatsPage = Math.Clamp(_shelfStatsPage, 0, Math.Max(0, _shelfStatsPages.Count - 1));
    }

    /// <summary>UpdateOptionsStats, once a second while the shelf is open: Stats values and "Ends at" follow playback.</summary>
    private void TickRustShelf()
    {
        if (!_rustShelfOpen) return;
        RefreshShelfStats();
        QueueRustOptions();
    }

    /// <summary>
    /// OnOptionsKeyDown's shelf moves: Left/Right walk the tabs and stop at the ends; Down from a tab lands on the
    /// selected item (Stats: its grid); in a row Left/Right walk it and stop at its ends, Up returns to the tab; on the
    /// Stats grid Left/Right flip pages and stop at the ends, Up returns to the tab. Down in the content stays.
    /// </summary>
    private void OnRustShelfKey(ShelfKey key)
    {
        var focused = FocusManager.GetFocusedElement();
        var rows = OptionsPaneRows(_optionsTab);
        if (ReferenceEquals(focused, OptionsTabButton(_optionsTab)))
        {
            if (_optionsTab == PlaybackOptionsTab.Stats && _shelfOnStats)
            {
                if (key == ShelfKey.Up) _shelfOnStats = false;
                else if (key is ShelfKey.Left or ShelfKey.Right
                    && PlaybackOptionsShelf.FlipPage(_shelfStatsPage, _shelfStatsPages.Count, key == ShelfKey.Right) is { } page)
                    _shelfStatsPage = page;
                QueueRustOptions();
                return;
            }
            if (key is ShelfKey.Left or ShelfKey.Right)
            {
                if (PlaybackOptionsTabs.NextTab(_optionsTabs, _optionsTab, forward: key == ShelfKey.Right) is { } next)
                    OptionsTabButton(next).Focus(FocusState.Keyboard);
            }
            else if (key == ShelfKey.Down)
            {
                if (_optionsTab == PlaybackOptionsTab.Stats && _shelfStatsPages.Count > 0) _shelfOnStats = true;
                else if (PlaybackOptionsTabs.EntryRow(RowSelection(_optionsTab, rows.Count), RowsEnabled(rows)) is >= 0 and var entry)
                    rows[entry].Focus(FocusState.Keyboard);
            }
            QueueRustOptions();
            return;
        }
        var index = rows.FindIndex(row => ReferenceEquals(row, focused));
        if (index < 0) return;
        var target = PlaybackOptionsShelf.MoveInRow(index, rows.Count, key, RowsEnabled(rows));
        if (target == -1) OptionsTabButton(_optionsTab).Focus(FocusState.Keyboard);
        else if (target is { } row) rows[row].Focus(FocusState.Keyboard);
    }

    private static string ShelfTabName(PlaybackOptionsTab tab) => tab.ToString().ToUpperInvariant();

    private void DrawRustShelf(object? sender, object args)
    {
        CompositionTarget.Rendering -= DrawRustShelf;
        _rustShelfQueued = false;
        if (!_rustShelfOpen || !OptionsOpen || _rustControls is not { IsOpen: true } rust || !RustPlayerSwitch.Enabled)
        {
            StopRustOptions();
            return;
        }
        try
        {
            if (_optionsTab != PlaybackOptionsTab.Stats) _shelfOnStats = false;
            var focused = FocusManager.GetFocusedElement();
            var item = OptionsPaneRows(_optionsTab).FindIndex(row => ReferenceEquals(row, focused));
            var onStats = _optionsTab == PlaybackOptionsTab.Stats && _shelfOnStats;
            using var stream = new MemoryStream();
            using (var json = new Utf8JsonWriter(stream))
            {
                json.WriteStartObject();
                json.WriteStartArray("tabs");
                foreach (var tab in _optionsTabs) json.WriteStringValue(ShelfTabName(tab));
                json.WriteEndArray();
                json.WriteNumber("tab", Math.Max(0, IndexOf(_optionsTabs, _optionsTab)));
                json.WriteBoolean("on_tab", item < 0 && !onStats);
                if (item >= 0) json.WriteNumber("item", item);
                else if (onStats) json.WriteNumber("item", 0);
                WriteShelfContent(json);
                json.WriteEndObject();
            }
            var model = Encoding.UTF8.GetString(stream.ToArray());
            if (model == _rustShelfSent) return;
            rust.PlayerShelf(model);
            _rustShelfSent = model;
            if (_optionsTab == PlaybackOptionsTab.Chapters && !_shelfPicturesAsked) _ = SendShelfPicturesAsync();
        }
        catch (Exception ex)
        {
            LogFailure("Rust options", ex);
        }

        static int IndexOf(IReadOnlyList<PlaybackOptionsTab> tabs, PlaybackOptionsTab tab)
        {
            for (var i = 0; i < tabs.Count; i++)
                if (tabs[i] == tab) return i;
            return -1;
        }
    }

    private void WriteShelfContent(Utf8JsonWriter json)
    {
        switch (_optionsTab)
        {
            case PlaybackOptionsTab.Info when _attempt is { Plan: { } plan } attempt:
                json.WriteStartObject("info");
                json.WriteString("eyebrow", OptionsEpisode.Visibility == Visibility.Visible ? OptionsEpisode.Text : string.Empty);
                json.WriteString("title", OptionsTitle.Text);
                var subtitles = _subtitleRows.FirstOrDefault(row => row.IsSelected)?.Name;
                json.WriteString("facts", PlaybackOptionsInfo.Facts(plan, _duration, subtitles, PlayingAudioTrack()));
                json.WriteString("ends", EndsAt(attempt) is { } ends ? "Ends at " + ends : string.Empty);
                json.WriteEndObject();
                break;
            case PlaybackOptionsTab.Stats:
                json.WriteStartObject("stats");
                json.WriteStartArray("rows");
                if (_shelfStatsPage < _shelfStatsPages.Count)
                {
                    foreach (var (label, value) in _shelfStatsPages[_shelfStatsPage])
                    {
                        json.WriteStartArray();
                        json.WriteStringValue(label);
                        json.WriteStringValue(value);
                        json.WriteEndArray();
                    }
                }
                json.WriteEndArray();
                var pages = Math.Max(1, _shelfStatsPages.Count);
                json.WriteNumber("page", Math.Min(_shelfStatsPage, pages - 1));
                json.WriteNumber("pages", pages);
                json.WriteString("label", PlaybackOptionsShelf.PageLabel(Math.Min(_shelfStatsPage, pages - 1), pages));
                json.WriteEndObject();
                break;
            case PlaybackOptionsTab.Video:
                json.WriteStartObject("pills");
                json.WriteStartArray("items");
                json.WriteStartObject();
                json.WriteString("label", "Auto-play next · " + AutoPlayRowValue.Text);
                json.WriteBoolean("selected", true);
                json.WriteEndObject();
                json.WriteEndArray();
                json.WriteString("hint", "Plays the next episode when this one ends");
                json.WriteEndObject();
                break;
            case PlaybackOptionsTab.Audio or PlaybackOptionsTab.Subtitles:
                json.WriteStartObject("pills");
                json.WriteStartArray("items");
                // The pill is enabled as its XAML row is: focus and the D-pad follow the rows, so the two never disagree.
                var buttons = OptionsPaneRows(_optionsTab);
                var tracks = _optionsTab == PlaybackOptionsTab.Audio ? _audioRows : _subtitleRows;
                for (var i = 0; i < tracks.Count; i++)
                {
                    var track = tracks[i];
                    json.WriteStartObject();
                    json.WriteString("label", track.Attributes is { Length: > 0 } attributes ? $"{track.Name} \u00B7 {attributes}" : track.Name);
                    json.WriteBoolean("selected", track.IsSelected);
                    json.WriteBoolean("enabled", i < buttons.Count ? buttons[i].IsEnabled : track.IsEnabled);
                    json.WriteEndObject();
                }
                json.WriteEndArray();
                json.WriteEndObject();
                break;
            case PlaybackOptionsTab.Chapters:
                json.WriteStartArray("chapters");
                var chapters = PlayingChapters();
                var hours = _duration >= 3600;
                for (var i = 0; i < chapters.Count; i++)
                {
                    json.WriteStartObject();
                    json.WriteString("caption", PlaybackOptionsShelf.ChapterCaption(i, chapters[i].StartSeconds ?? 0, hours));
                    json.WriteString("key", i.ToString(CultureInfo.InvariantCulture));
                    json.WriteEndObject();
                }
                json.WriteEndArray();
                break;
        }
    }

    /// <summary>When the title ends at the playing rate, as the controls' remaining time says it ("9:41 PM").</summary>
    private string? EndsAt(Attempt attempt)
    {
        if (_duration is not > 0 || !double.IsFinite(_duration.Value)) return null;
        var left = Math.Max(0, _duration.Value - SourcePosition(attempt));
        var speed = attempt.Media?.Player?.PlaybackSession?.PlaybackRate ?? 1;
        var wall = speed > 0 && double.IsFinite(speed) ? left / speed : left;
        var clock = DateTime.Now;
        return wall > 0 && wall < (DateTime.MaxValue - clock).TotalSeconds ? clock.AddSeconds(wall).ToString("t") : null;
    }

    /// <summary>
    /// The chapters' thumbnails (Silo's chapter images) from the shared artwork cache, as files for Rust's picture
    /// workers; a chapter without one, or whose picture can't be had, stays a plain tile.
    /// </summary>
    private async Task SendShelfPicturesAsync()
    {
        _shelfPicturesAsked = true;
        if (_attempt is not { } attempt) return;
        var chapters = PlayingChapters();
        for (var i = 0; i < chapters.Count; i++)
        {
            if (PlaybackOptionsShelf.ChapterArt(chapters[i].ThumbnailUrl, attempt.Client.Server) is not { } uri) continue;
            string? path = null;
            try { path = await Artwork.CachedFileAsync(uri); }
            catch (Exception ex) { LogFailure("chapter picture", ex); }
            if (!_rustShelfOpen || !ReferenceEquals(_attempt, attempt) || _rustControls is not { IsOpen: true } rust) return;
            rust.PlayerShelfPicture(i.ToString(CultureInfo.InvariantCulture), path);
        }
    }

    private void StopRustOptions()
    {
        if (_rustShelfQueued)
        {
            CompositionTarget.Rendering -= DrawRustShelf;
            _rustShelfQueued = false;
        }
        if (!_rustShelfOpen) return;
        _rustShelfOpen = false;
        _rustShelfSent = null;
        OptionsPanel.GotFocus -= OnRustOptionsChanged;
        OptionsPanel.Opacity = 1;
        if (_rustControls is { IsOpen: true } rust) rust.PlayerShelf(null);
        // Closed without the controls coming back (the player is leaving): they go with the shelf.
        if (!_controls.Visible) RustControlsHidden();
    }
}
