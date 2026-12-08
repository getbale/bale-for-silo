using Bale.Core;
using Bale.Core.Browse;

namespace Bale.Xbox.Services;

/// <summary>
/// The rows Home last showed, so Customize Home can draw each row's title count and thumbnails without another Home
/// read (TvHomeSectionsEditor.kt shared the populated Home result the same way). Keyed by client and profile, so a
/// stale session's rows are never shown. It holds no layout: the layout is the profile's, on the server.
/// </summary>
internal static class HomeRowsSnapshot
{
    private static SiloClient? _client;
    private static string? _profile;
    private static IReadOnlyList<MediaRow>? _rows;

    public static void Remember(SiloClient client, string? profileId, IReadOnlyList<MediaRow> rows)
    {
        if (!ReferenceEquals(client, Session.Client) || client.ProfileId != profileId) return;
        _client = client;
        _profile = profileId;
        _rows = rows.Where(row => row.Cards.Count > 0).ToList();
    }

    public static bool TryGet(SiloClient client, out IReadOnlyList<MediaRow> rows)
    {
        rows = [];
        if (!ReferenceEquals(client, _client) || client.ProfileId != _profile || _rows is null) return false;
        rows = _rows;
        return true;
    }
}
