using Bale.Core;
using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>
/// What Customize Home shows of Home's rows, each row's title count and thumbnails, kept so that it opens again without
/// another Home read (TvHomeSectionsEditor.kt shared the populated Home result the same way). Keyed by client and
/// profile, so a stale session's rows are never shown. It holds no layout: the layout is the profile's, on the server.
/// </summary>
internal static class HomeRowsSnapshot
{
    private static SiloClient? _client;
    private static string? _profile;
    private static IReadOnlyList<LandingRowPreview>? _rows;

    public static void Remember(SiloClient client, string? profileId, IReadOnlyList<LandingRowPreview> rows)
    {
        if (!ReferenceEquals(client, Session.Client) || client.ProfileId != profileId) return;
        _client = client;
        _profile = profileId;
        _rows = rows;
    }

    public static bool TryGet(SiloClient client, out IReadOnlyList<LandingRowPreview> rows)
    {
        rows = Array.Empty<LandingRowPreview>();
        if (!ReferenceEquals(client, _client) || client.ProfileId != _profile || _rows is null) return false;
        rows = _rows;
        return true;
    }
}
