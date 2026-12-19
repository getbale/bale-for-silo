using Bale.Core;
using Bale.Core.Detail;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

/// <summary>
/// DetailPage's own panels over the Rust Detail page, as the Rust landing hosts the card menu and the reader: the
/// synopsis reader (Select on the synopsis), the "…" More popover (ui-pages B.1: on the right content edge, its bottom
/// level with the buttons; the shared Rust menu panel places it from its anchor) with Audio, Subtitles, Version and
/// Edition drilling into a selector in the same panel, Favorites, Watched and the season's Watched. The picks are DetailPage's
/// PlaybackSelectionState; Play, Start Over and an episode play with them (LaunchSelection). The panels take XAML
/// focus while open; closing gives it back to Rust's page, its focus still on "…".
/// </summary>
public sealed partial class RustDetailPage
{
    private readonly PlaybackSelectionState _selections = new();
    private PlaybackSummaryValues? _playback;
    private PlaybackSelectorKind _selectorKind;
    private DetailMoreAction? _selectorParent;
    private ItemDetail? _selectorDetail;
    private int _trackChoiceRevision;
    private bool _busy;

    /// <summary>DetailPage.PlaybackDetail: a series' Play episode's own detail (never the container's files).</summary>
    private ItemDetail? PlaybackDetail => _detail is { } detail
        ? detail.PlaysEpisodes ? (_playDetail is { } episode && episode.ContentId == _episodeId ? episode : null) : detail
        : null;

    private bool PanelOpen => MoreMenu.IsOpen || SelectorMenu.IsOpen || SynopsisReader.IsOpen;

    private void InitPanels()
    {
        SynopsisReader.Dismissed += GiveFocusBack;
        SelectorMenu.UseRust = true;
        SelectorMenu.Dismissed += DismissSelector;
        MoreMenu.UseRust = true;
        MoreMenu.Dismissed += () => DismissMore();
    }

    /// <summary>Back closes the open panel first (DetailPage.OnBack).</summary>
    private bool PanelBack()
    {
        if (SynopsisReader.Dismiss()) return true;
        if (SelectorMenu.IsOpen)
        {
            DismissSelector();
            return true;
        }
        return DismissMore();
    }

    /// <summary>Back or an outside tap on More: it closes and focus returns to Rust's "…".</summary>
    private bool DismissMore()
    {
        if (!MoreMenu.IsOpen) return false;
        MoreMenu.Hide();
        GiveFocusBack();
        return true;
    }

    private void GiveFocusBack()
    {
        if (!PanelOpen && _rust is not null) Host.Focus(FocusState.Programmatic);
    }

    /// <summary>DetailPage.OnSynopsisClick: every synopsis opens in the reader, the episode's when the hero shows it.</summary>
    private void OpenReader()
    {
        if (_detail is not { } detail || PanelOpen) return;
        var episode = detail.IsSeries && !_seriesOverview ? PlayEpisode : null;
        var content = SynopsisReaderContent.FromDetail(detail, episode);
        if (content.Synopsis is null) return;
        SynopsisReader.ShowReader(content, () => Host.Focus(FocusState.Programmatic));
    }

    /// <summary>DetailPage.ShowMoreMenu.</summary>
    private void ShowMoreMenu(DetailMoreAction? preferred = null)
    {
        if (_detail is not { } detail || PanelOpen || !PlaceMoreAnchor()) return;
        var season = _shown >= 0 && _shown < _seasons.Count ? _seasons[_shown] : null;
        var episodeShown = detail.IsSeries && !_seriesOverview;
        var state = new DetailMoreState(
            ShowSeriesInfo: episodeShown,
            IsFavorite: detail.Flags.IsFavorite,
            WatchedLabel: DetailActions.WatchedLabel(detail.Type, detail.Flags.Played),
            ShowSeasonWatched: episodeShown && season is { EpisodeCount: > 0, ContentId.Length: > 0 },
            SeasonWatchedLabel: season is null ? string.Empty : $"Mark {season.Title} {(season.Played ? "Unwatched" : "Watched")}",
            // A standalone episode or season (its series didn't load in its place): the C# page's Go to rows.
            ShowGoToSeason: DetailRouting.ShowsGoToSeason(detail),
            GoToSeasonLabel: $"Go to Season {detail.SeasonNumber}",
            ShowGoToSeries: DetailRouting.ShowsGoToSeries(detail));
        var playbackActions = PlaybackActions();
        var actions = new List<(DetailMoreAction Action, OverlayMenuRow Row)>();
        foreach (var (action, label, value) in playbackActions) Add(action, label, value, drillIn: true);
        if (state.ShowSeriesInfo) Add(DetailMoreAction.ShowSeriesInfo, "Show Series Info");
        Add(DetailMoreAction.ToggleFavorite, state.IsFavorite ? "Remove from Favorites" : "Add to Favorites");
        Add(DetailMoreAction.ToggleWatched, state.WatchedLabel);
        if (state.ShowSeasonWatched) Add(DetailMoreAction.ToggleSeasonWatched, state.SeasonWatchedLabel);
        if (state.ShowGoToSeason) Add(DetailMoreAction.GoToSeason, state.GoToSeasonLabel);
        if (state.ShowGoToSeries) Add(DetailMoreAction.GoToSeries, "Go to Series");
        // ST-6a: when the panel can't open, the toast shows and focus stays on "…".
        if (!MoreMenu.Show("More", actions.Select(entry => entry.Row).ToArray(), () => AnchorRect(MoreMenu),
                initialRow: actions.FindIndex(entry => entry.Action == preferred), dividerBefore: playbackActions.Length))
            GiveFocusBack();

        void Add(DetailMoreAction action, string label, string? value = null, bool drillIn = false) =>
            actions.Add((action, new OverlayMenuRow(label, () => ChooseMore(action), value, DrillIn: drillIn)));
    }

    /// <summary>The "…" anchor in <paramref name="panel"/>'s coordinates.</summary>
    private Rect AnchorRect(UIElement panel) =>
        MoreAnchor.TransformToVisual(panel).TransformBounds(new Rect(0, 0, MoreAnchor.ActualWidth, MoreAnchor.ActualHeight));

    private void ChooseMore(DetailMoreAction action)
    {
        if (!MoreMenu.IsOpen) return;
        OnMoreAction(action);
    }

    /// <summary>Puts the invisible anchor on Rust's More action.</summary>
    private bool PlaceMoreAnchor()
    {
        var more = -1;
        for (var i = 0; i < _actions.Count; i++)
            if (_actions[i].Kind == "more") more = i;
        if (more < 0 || _rust?.DetailActionRect(more) is not { } anchor) return false;
        try
        {
            var width = Host.ActualWidth;
            Canvas.SetLeft(MoreAnchor, anchor.X * width);
            Canvas.SetTop(MoreAnchor, anchor.Y * width);
            MoreAnchor.Width = anchor.Width * width;
            MoreAnchor.Height = anchor.Height * width;
            MoreAnchor.UpdateLayout();
            return true;
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: More anchor", ex);
            return false;
        }
    }

    /// <summary>
    /// DetailPage.V2PlaybackActions: the selectors that can open, with the values the details line shows; none on an item
    /// that can't play (<see cref="Playability"/>).
    /// </summary>
    private (DetailMoreAction Action, string Label, string? Value)[] PlaybackActions()
    {
        // An audiobook can't play yet: "…" keeps Favorite and Watched only (ui-pages B.1, decisions #41).
        if (PlaybackDetail is not { } detail || !Playability.CanPlay(_detail?.Type)) return [];
        var selection = _selections.For(detail);
        var version = PlaybackFormatting.SelectDisplayVersion(detail, selection);
        var edition = version is null ? null
            : PlaybackEditions.Current(PlaybackEditions.For(detail.Versions, detail.PlaybackVariants), version)?.Label;
        (PlaybackSelectorKind Kind, DetailMoreAction Action, string Label, string? Value)[] rows =
        [
            (PlaybackSelectorKind.Audio, DetailMoreAction.Audio, "Audio", _playback?.Audio),
            (PlaybackSelectorKind.Subtitles, DetailMoreAction.Subtitles, "Subtitles", _playback?.Subtitles),
            // Edition before Version, as Silo's web app: an edition holds its versions (decision 38).
            (PlaybackSelectorKind.Edition, DetailMoreAction.Edition, "Edition", edition),
            (PlaybackSelectorKind.Version, DetailMoreAction.Version, "Version", _playback?.Version),
        ];
        return rows.Where(row => PlaybackFormatting.SelectorIsInteractive(row.Kind, detail, selection))
            .Select(row => (row.Action, row.Label, row.Value)).ToArray();
    }

    /// <summary>DetailPage.OnMoreActionSelected.</summary>
    private void OnMoreAction(DetailMoreAction action)
    {
        MoreMenu.Hide();
        switch (action)
        {
            case DetailMoreAction.Version:
                OpenSelector(PlaybackSelectorKind.Version, "Version", action);
                return;
            case DetailMoreAction.Audio:
                OpenSelector(PlaybackSelectorKind.Audio, "Audio", action);
                return;
            case DetailMoreAction.Subtitles:
                OpenSelector(PlaybackSelectorKind.Subtitles, "Subtitles", action);
                return;
            case DetailMoreAction.Edition:
                OpenSelector(PlaybackSelectorKind.Edition, "Edition", action);
                return;
            case DetailMoreAction.ShowSeriesInfo:
                // DetailPage.ShowSeriesInfoAsync: the hero returns to the series.
                _seriesOverview = true;
                if (_rust is { } rust) ShowTop(rust);
                break;
            case DetailMoreAction.ToggleFavorite:
                _ = ToggleAsync(flags => flags with { IsFavorite = !flags.IsFavorite },
                    (feed, id, flags) => feed.SetFavoriteAsync(id, flags.IsFavorite));
                break;
            case DetailMoreAction.ToggleWatched:
                _ = ToggleAsync(flags => flags with { Played = !flags.Played },
                    (feed, id, flags) => feed.SetPlayedAsync(id, flags.Played));
                break;
            case DetailMoreAction.ToggleSeasonWatched:
                _ = ToggleSeasonWatchedAsync();
                break;
            case DetailMoreAction.GoToSeason:
                if (_detail is { SeriesId: { } seasonSeries, SeasonNumber: { } number })
                {
                    var (page, parameter) = DetailRoute.Target(new SeriesDetailEntry(seasonSeries, number, null));
                    Frame.Navigate(page, parameter);
                }
                return;
            case DetailMoreAction.GoToSeries:
                if (_detail?.SeriesId is { } series) DetailRoute.Navigate(Frame, series);
                return;
        }
        GiveFocusBack();
    }

    /// <summary>DetailPage.OpenSelectorMenu: only an interactive selector opens; else back to More on that row.</summary>
    private void OpenSelector(PlaybackSelectorKind kind, string label, DetailMoreAction parent)
    {
        if (PlaybackDetail is not { } detail || !PlaybackFormatting.SelectorIsInteractive(kind, detail, _selections.For(detail)))
        {
            ShowMoreMenu(parent);
            return;
        }
        _selectorKind = kind;
        _selectorParent = parent;
        _selectorDetail = detail;
        var options = PlaybackFormatting.SelectorOptions(kind, detail, _selections.For(detail));
        var rows = options.Select(option => new OverlayMenuRow(option.Title, () => OnOptionChosen(option), option.Detail,
            Selected: option.IsSelected, Enabled: option.IsEnabled)).ToArray();
        // ST-6a: when the panel can't open, the toast shows and focus goes back to "…", not to More.
        if (!SelectorMenu.Show(label, rows, () => AnchorRect(SelectorMenu), PlaybackSelectorNavigation.InitialIndex(options), drillIn: true))
        {
            _selectorParent = null;
            _selectorDetail = null;
            GiveFocusBack();
        }
    }

    /// <summary>Back in a selector: back to More on the row that opened it (TVActionPopoverMenu).</summary>
    private void DismissSelector()
    {
        var parent = _selectorParent;
        SelectorMenu.Hide();
        _selectorParent = null;
        _selectorDetail = null;
        if (parent is { } row) ShowMoreMenu(row);
        else GiveFocusBack();
    }

    /// <summary>DetailPage.OnPlaybackOptionChosen: the pick applies at once; audio and subtitles are saved as preferences.</summary>
    private async void OnOptionChosen(PlaybackSelectorOption option)
    {
        var detail = _selectorDetail;
        SelectorMenu.Hide();
        _selectorParent = null;
        _selectorDetail = null;
        GiveFocusBack();
        if (detail is null || PlaybackDetail?.ContentId != detail.ContentId || _rust is not { } rust) return;
        var kind = _selectorKind;
        var selection = _selections.Select(detail, kind, option);
        ShowTop(rust);
        if (kind is PlaybackSelectorKind.Edition or PlaybackSelectorKind.Version || Session.Client is not { } client
            || PlaybackFormatting.SelectDisplayVersion(detail, selection) is not { } version) return;
        var revision = ++_trackChoiceRevision;
        try
        {
            await client.Detail.SaveTrackChoiceAsync(detail, version, kind, option.TrackIndex);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail playback choice", ex);
            return;
        }
        if (revision != _trackChoiceRevision || _detail is not { } owner
            || PlaybackTrackChoices.OwnerId(owner) != PlaybackTrackChoices.OwnerId(detail)) return;
        // DetailPage.RefreshPlaybackChoicesAsync: read the target again for its new effective tracks.
        try
        {
            client.Detail.Forget(detail.ContentId);
            var refreshed = await client.Detail.GetAsync(detail.ContentId);
            if (revision != _trackChoiceRevision || _detail?.ContentId != owner.ContentId || _rust is not { } current) return;
            if (owner.PlaysEpisodes)
            {
                if (_episodeId != detail.ContentId) return;
                _playDetail = refreshed;
            }
            else
            {
                _detail = owner with
                {
                    Versions = refreshed.Versions,
                    PlaybackVariants = refreshed.PlaybackVariants,
                    LastFileId = refreshed.LastFileId,
                    LastEditionKey = refreshed.LastEditionKey,
                    EffectiveSubtitleLanguage = refreshed.EffectiveSubtitleLanguage,
                    EffectiveSubtitleMode = refreshed.EffectiveSubtitleMode,
                    EffectiveShowForcedSubtitles = refreshed.EffectiveShowForcedSubtitles,
                    EffectiveSubtitleTrackSignature = refreshed.EffectiveSubtitleTrackSignature,
                };
            }
            ShowTop(current);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail playback choice refresh", ex);
        }
    }

    /// <summary>DetailPage.LaunchSelection: start on exactly what the Subtitles value shows, Auto preview included.</summary>
    private PlaybackSelection LaunchSelection(ItemDetail playable)
    {
        var selection = _selections.For(playable);
        var version = PlaybackFormatting.SelectDisplayVersion(playable, selection);
        var automaticAudio = PlaybackAudioSelection.AutomaticAudioOrdinal(version, _preferredAudioLanguage,
            _audioCapabilities, _selections.PendingAudioChoiceFor(playable));
        return selection with
        {
            SubtitleIndex = PlaybackSummaryValues.SubtitleLaunchIndex(playable, selection.FileId, selection.AudioIndex,
                selection.SubtitleIndex, automaticAudioResolutionKnown: _audioCapabilities is not null,
                automaticAudioTrackOrdinal: automaticAudio, subtitleAutoContext: _subtitleAutoContext,
                selectedEditionId: selection.EditionId),
        };
    }

    /// <summary>DetailPage.ToggleAsync for Favorites and Watched: the title's flag on the server, then the page.</summary>
    private async Task ToggleAsync(Func<ItemFlags, ItemFlags> change, Func<DetailFeed, string, ItemFlags, Task> write)
    {
        if (_busy || _detail is not { } detail || Session.Client is not { } client) return;
        _busy = true;
        try
        {
            var flags = change(detail.Flags);
            await write(client.Detail, detail.ContentId, flags);
            if (_detail?.ContentId != detail.ContentId || _rust is not { } rust) return;
            _detail = _detail with { Flags = flags };
            Show(rust);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: toggle", ex);
        }
        finally
        {
            _busy = false;
        }
    }

    /// <summary>DetailPage.ToggleSeasonWatchedAsync: one write for the season (the server expands it), then its episodes.</summary>
    private async Task ToggleSeasonWatchedAsync()
    {
        if (_busy || _detail is not { } detail || _shown < 0 || _shown >= _seasons.Count || Session.Client is not { } client) return;
        var index = _shown;
        var season = _seasons[index];
        if (season.ContentId.Length == 0) return;
        _busy = true;
        try
        {
            await client.Detail.SetPlayedAsync(season.ContentId, !season.Played);
            if (_detail?.ContentId != detail.ContentId || _rust is not { } rust || _life is not { } life) return;
            var seasons = await client.Detail.SeasonsAsync(detail.ContentId, life.Token);
            _seasons = seasons;
            _episodes.Remove(index);
            await SelectSeasonAsync(rust, detail, index, firstEpisode: false, life.Token);
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: season watched", ex);
        }
        finally
        {
            _busy = false;
        }
    }
}

public enum DetailMoreAction
{
    ShowSeriesInfo,
    ToggleFavorite,
    ToggleWatched,
    ToggleSeasonWatched,
    GoToSeason,
    GoToSeries,
    Version,
    Audio,
    Subtitles,
    Edition,
}

/// <summary>What the Detail page's "…" More menu offers for the title shown.</summary>
public sealed record DetailMoreState(
    bool ShowSeriesInfo,
    bool IsFavorite,
    string WatchedLabel,
    bool ShowSeasonWatched,
    string SeasonWatchedLabel,
    bool ShowGoToSeason,
    string GoToSeasonLabel,
    bool ShowGoToSeries);
