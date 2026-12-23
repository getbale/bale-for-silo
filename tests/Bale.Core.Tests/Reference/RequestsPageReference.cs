// What the Requests page kept of its rows before they moved to Rust (docs/rust-port.md, "Page data"), for differential tests
// only: Views/RequestViews.cs, UpdateRows and EnterFromMenu of RequestsPage.xaml.cs, and SendRust, OnRustEvent and
// EnrichRustHeroAsync of RequestsPage.RustV2.cs. The page's fields are fields here.
using System.Collections.ObjectModel;
using Bale.Core.Browse;

namespace Bale.Core.Tests.Reference.Requests;

/// <summary>One request card: its title, kept by identity so per-row focus survives a refresh.</summary>
internal sealed class RequestCardView(RequestTitle item)
{
    public RequestTitle Item { get; private set; } = item;

    public void Update(RequestTitle item) => Item = item;
}

/// <summary>TvRequestsPage.kt: row-unique keys and surviving instances keep per-row focus across refreshes.</summary>
internal sealed class RequestRowView(RequestRow row)
{
    public string Key { get; } = row.Key;
    public string Title { get; private set; } = row.Title;
    public ObservableCollection<RequestCardView> Cards { get; } = new(row.Items.Select(item => new RequestCardView(item)));
    public RequestCardView? LastFocused { get; set; }

    public void Update(RequestRow row)
    {
        var rememberedIndex = LastFocused is { } last ? Cards.IndexOf(last) : -1;
        Title = row.Title;
        var index = 0;
        foreach (var item in row.Items)
        {
            var existing = Cards.Skip(index).FirstOrDefault(card => card.Item.Key == item.Key);
            if (existing is null) Cards.Insert(index, new RequestCardView(item));
            else
            {
                var previous = Cards.IndexOf(existing);
                if (previous != index) Cards.Move(previous, index);
                existing.Update(item);
            }
            index++;
        }
        while (Cards.Count > index) Cards.RemoveAt(Cards.Count - 1);
        // TvRequestsPage.kt: a focused card that left (removed or cancelled) hands focus to the card that took its place.
        if (LastFocused is not null && !Cards.Contains(LastFocused))
            LastFocused = Cards.Count > 0 ? Cards[Math.Clamp(rememberedIndex, 0, Cards.Count - 1)] : null;
    }
}

internal sealed class RequestsPageReference
{
    private readonly ObservableCollection<RequestRowView> _rows = new();
    private readonly Dictionary<string, int> _rustSlots = new();
    private readonly Dictionary<string, RustLandingHero> _rustHeroes = new();
    private RequestRowView? _lastRow;

    public IReadOnlyList<RequestRowView> Rows => _rows;

    /// <summary>The row and card that take focus.</summary>
    public (int Row, int Column) Place
    {
        get
        {
            if (_rows.Count == 0) return (0, 0);
            var row = _lastRow is { } last && _rows.Contains(last) ? last : _rows[0];
            return (_rows.IndexOf(row), RememberedColumn(row));
        }
    }

    public void UpdateRows(IReadOnlyList<RequestRow> rows)
    {
        _rustHeroes.Clear();
        var index = 0;
        foreach (var row in rows)
        {
            var existing = _rows.Skip(index).FirstOrDefault(view => view.Key == row.Key);
            if (existing is null) _rows.Insert(index, new RequestRowView(row));
            else
            {
                var previous = _rows.IndexOf(existing);
                if (previous != index) _rows.Move(previous, index);
                existing.Update(row);
            }
            index++;
        }
        while (_rows.Count > index) _rows.RemoveAt(_rows.Count - 1);
        if (_lastRow is not null && !_rows.Contains(_lastRow)) _lastRow = _rows.FirstOrDefault();
    }

    /// <summary>OnRustEvent: the viewer moved.</summary>
    public void FocusChanged(int row, int card, int returnSlot)
    {
        var focusedRow = _rows[row];
        _lastRow = focusedRow;
        focusedRow.LastFocused = focusedRow.Cards[card];
        _rustSlots[focusedRow.Key] = returnSlot;
    }

    public void EnterFromMenu()
    {
        _lastRow = null;
        foreach (var row in _rows) row.LastFocused = null;
    }

    /// <summary>CloseRust: the page is left, its rows stay.</summary>
    public void Close() => _rustHeroes.Clear();

    /// <summary>SendRust: the rows as bale_ui_landing_set_rows reads them.</summary>
    public string Json(Func<string, string> pictureKey) => RustLandingItemsReference.Json(_rows.Select(row => new LandingFaceRow(row.Title, false,
        row.Cards.Select(card => new LandingFace(RequestDrawingReference.Card(card.Item), false,
            _rustHeroes.GetValueOrDefault(card.Item.Key) ?? RequestDrawingReference.LandingHero(card.Item))).ToArray(),
        RememberedColumn(row), _rustSlots.GetValueOrDefault(row.Key))), null, CardOverlayPreset.Classic, null, pictureKey);

    /// <summary>EnrichRustHeroAsync, once its reads are here: what bale_ui_landing_set_hero reads; null when nothing changed.</summary>
    /// <param name="logo">Of the title's library item, when it has one.</param>
    public string? Enrich(RequestTitle item, RequestDetailState state, Uri? logo, Func<string, string> pictureKey)
    {
        var hero = RequestDrawingReference.LandingHero(item, state);
        if (item.LibraryItemToOpen is not null) hero = hero with { Logo = logo?.AbsoluteUri };
        if (_rustHeroes.TryGetValue(item.Key, out var previous)
            && RustLandingItems.HeroJson(item.Key, previous) == RustLandingItems.HeroJson(item.Key, hero)
            && previous.Logo == hero.Logo) return null;
        _rustHeroes[item.Key] = hero;
        if (hero.Logo is { } url) hero = hero with { Logo = pictureKey(url) };
        return RustLandingItems.HeroJson(item.Key, hero, includeLogo: true);
    }

    private static int RememberedColumn(RequestRowView row) =>
        row.LastFocused is { } remembered ? Math.Max(0, row.Cards.IndexOf(remembered)) : 0;
}
