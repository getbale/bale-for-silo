using System.Collections.ObjectModel;
using Bale.Core.Requests;

namespace Bale.Xbox.Views;

/// <summary>One request card: its title, kept by identity so per-row focus survives a refresh.</summary>
public sealed class RequestCardView(RequestTitle item)
{
    public RequestTitle Item { get; private set; } = item;

    public void Update(RequestTitle item) => Item = item;
}

/// <summary>TvRequestsPage.kt: row-unique keys and surviving instances keep per-row focus across refreshes.</summary>
public sealed class RequestRowView(RequestRow row)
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

// The Frame journal retains this per-entry snapshot; recommendations push distinct instances.
public sealed record RequestDetailEntry(string MediaType, long TmdbId)
{
    public string FocusArea { get; set; } = "primary";
    public string? RecommendationKey { get; set; }
}
