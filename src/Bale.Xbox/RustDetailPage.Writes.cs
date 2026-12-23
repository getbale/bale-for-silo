using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Services;

namespace Bale.Xbox;

/// <summary>
/// The page's writes: Watchlist, Favorites and Watched on the title, Watched on the season, and the card menu's on an
/// episode, a related title or a collection's title. A write never moves focus (behavior-spec FR-6); after a Watched one
/// the page takes the server's new state in place, nothing cleared.
/// </summary>
public sealed partial class RustDetailPage
{
    private readonly DetailWrites _writes = new();
    // The last action's failure, on the details line until the next action starts (ui-pages B.2 item 4); empty: none.
    private string _alert = string.Empty;

    private void ShowAlert(string text)
    {
        if (_alert == text) return;
        _alert = text;
        if (_rust is { } rust) ShowTop(rust);
    }

    /// <summary>Shows the change at once; it goes back when the server refuses it.</summary>
    private async Task ToggleAsync(CardAction action)
    {
        if (_detail is not { } detail || Session.Client is not { } client) return;
        var before = detail.Flags;
        var written = await _writes.RunAsync(
            () => ShowFlags(CardMenu.Toggle(before, action), alert: string.Empty),
            () => CardMenu.ToggleAsync(client.Detail, detail.ContentId, before, action),
            ex =>
            {
                Log.Error("Rust detail: toggle", ex);
                ShowFlags(before, DetailWrites.FailedMessage);
            });
        if (written && action == CardAction.Watched) await RefreshWatchedAsync();
    }

    private void ShowFlags(ItemFlags flags, string alert)
    {
        if (_detail is not { } detail) return;
        _detail = detail with { Flags = flags };
        _alert = alert;
        if (_rust is { } rust) ShowTop(rust);
    }

    /// <summary>One write for the season (the server expands it to its episodes); the cards follow with the re-read.</summary>
    private async Task ToggleSeasonWatchedAsync()
    {
        if (_shown < 0 || _shown >= _seasons.Count || Session.Client is not { } client) return;
        var season = _seasons[_shown];
        if (season.ContentId.Length == 0) return;
        var written = await _writes.RunAsync(
            () => ShowAlert(string.Empty),
            () => client.Detail.SetPlayedAsync(season.ContentId, !season.Played),
            ex =>
            {
                Log.Error("Rust detail: season watched", ex);
                ShowAlert(DetailWrites.FailedMessage);
            });
        if (written) await RefreshWatchedAsync();
    }

    /// <summary>
    /// The state after a Watched write: Resume, time left and Start Over, a series' season counts and its loaded episodes. The
    /// write stands when this read fails.
    /// </summary>
    private async Task RefreshWatchedAsync()
    {
        var landed = _writes.WatchedLanded();
        if (_detail is not { } detail || _rust is not { } rust || _life is not { } life || Session.Client is not { } client) return;
        var token = life.Token;
        try
        {
            var loaded = _episodes.Keys.Select(index => _seasons[index].Number).ToArray();
            var state = await DetailWatchedState.ReadAsync(client.Detail, detail, PlayEpisode?.ContentId, loaded, token);
            if (!_writes.IsLatest(landed) || !Owns(rust, detail, token) || _detail is not { } shown) return;
            _detail = shown.WithWatchedState(state.Title, keepPlayed: _writes.Running);
            if (state.Playing is { } playing && _playDetailFor == playing.ContentId)
            {
                _playDetail = (_playDetail ?? playing).WithWatchedState(playing);
                _playDetailLoading = false;
            }
            _seasons = state.SeasonsFor(_seasons);
            foreach (var index in _episodes.Keys.ToArray())
                if (state.Episodes.TryGetValue(_seasons[index].Number, out var episodes)) _episodes[index] = episodes;
            // The buttons first: focus follows its button there when Start Over goes.
            ShowTop(rust);
            if (detail.IsSeries) Show(rust);
        }
        catch (OperationCanceledException) when (token.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Rust detail: watched refresh", ex);
            if (_writes.IsLatest(landed)) ShowAlert(DetailWatchedState.FailedMessage(detail));
        }
    }

    private void PutEpisode(EpisodeCard episode)
    {
        foreach (var index in _episodes.Keys.ToArray()) _episodes[index] = CardMenu.Put(_episodes[index], episode);
        ShowPutCard();
    }

    private void PutRelated(MediaCard card)
    {
        _similar = CardMenu.Put(_similar, card);
        ShowPutCard();
    }

    private void PutCollectionTitle(MediaCard card)
    {
        if (_collections is { } row) _collections = row with { Cards = CardMenu.Put(row.Cards, card) };
        ShowPutCard();
    }

    /// <summary>The card menu started an action of its own; its failure shows in the menu's status.</summary>
    private void ShowPutCard()
    {
        _alert = string.Empty;
        if (_rust is { } rust) Show(rust);
    }
}
