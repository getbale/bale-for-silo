using Bale.Core.Detail;
using Bale.Core.Native;

namespace Bale.Core.Browse;

public sealed partial class GridFeed
{
    /// <summary>The people of a search, at most twenty. A failure finds nobody, except for a rejected login.</summary>
    /// <param name="type">"movie", "series" or "audiobook"; null for all.</param>
    public async Task<IReadOnlyList<SearchPerson>> SearchPeopleAsync(string query, string? type = null, bool showAudiobooks = false,
        CancellationToken cancellationToken = default)
    {
        cancellationToken.ThrowIfCancellationRequested();
        var people = await _native.CallAsync("search.people", BaleCoreApiJson.Default.FoundPersonArray, cancellationToken, json =>
        {
            json.WriteString("query", query);
            json.WriteString("type", type);
            json.WriteBoolean("show_audiobooks", showAudiobooks);
        }).ConfigureAwait(false);
        return people.Select(person => new SearchPerson(person.Id, person.Name, person.Photo)).ToArray();
    }

    /// <summary>
    /// TvItemDetailViewModel.openPerson: the id of a cast credit's person. An older credit has none and finds it by the
    /// name; null when that finds nobody, or fails for anything but a rejected login.
    /// </summary>
    public async Task<string?> ResolvePersonAsync(CastMember member, CancellationToken cancellationToken = default)
    {
        if (!string.IsNullOrWhiteSpace(member.PersonId)) return member.PersonId;
        cancellationToken.ThrowIfCancellationRequested();
        return (await _native.CallAsync("people.resolve", BaleCoreApiJson.Default.ResolvedPerson, cancellationToken,
            json => json.WriteString("name", member.Name)).ConfigureAwait(false)).Id;
    }
}
