using System.Globalization;
using Bale.Core.Detail;
using Bale.Core.Native;
using Bale.Core.People;

namespace Bale.Core.Browse;

/// <summary>The Person page's header, its texts as they are drawn.</summary>
/// <param name="Metadata">Born, died or age, and the birthplace.</param>
public sealed record PersonFacts(string Id, string Name, Uri? Photo, string? Bio, string[] Metadata);

/// <summary>The values a Filter panel offers; a list the server doesn't send is empty.</summary>
public sealed record LibraryFacetValues(string[] Genres, string[] ContentRatings, string[] Resolutions, string[] Studios, string[] Networks,
    string[] Countries, string[] AudioLanguages, string[] SubtitleLanguages, string[] OriginalLanguages, string[] Authors, string[] Narrators,
    string[] Series);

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

    /// <param name="today">For the age.</param>
    public Task<PersonFacts> PersonProfileAsync(string personId, DateOnly today, CancellationToken cancellationToken = default)
    {
        cancellationToken.ThrowIfCancellationRequested();
        return _native.CallAsync("person.profile", BaleCoreApiJson.Default.PersonFacts, cancellationToken, json =>
        {
            json.WriteString("person_id", personId);
            json.WriteString("today", today.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture));
        });
    }

    /// <summary>The media types a person's page offers, All first. What can't be read hides none.</summary>
    public async Task<IReadOnlyList<PersonMediaFilter>> PersonFiltersAsync(string personId, bool showAudiobooks = true,
        CancellationToken cancellationToken = default)
    {
        cancellationToken.ThrowIfCancellationRequested();
        var types = await _native.CallAsync("person.filters", BaleCoreApiJson.Default.StringArray, cancellationToken, json =>
        {
            json.WriteString("person_id", personId);
            json.WriteBoolean("show_audiobooks", showAudiobooks);
        }).ConfigureAwait(false);
        return PersonMediaFilter.Choices.Where(filter => types.Contains(filter.Type)).ToArray();
    }

    /// <summary>The values the Filter panel of a library, a collection or a saved list offers.</summary>
    public Task<LibraryFacetValues> FiltersAsync(string? libraryId, string? collectionId = null, bool userCollection = false,
        string? personalList = null, CancellationToken cancellationToken = default)
    {
        cancellationToken.ThrowIfCancellationRequested();
        return _native.CallAsync("catalog.filters", BaleCoreApiJson.Default.LibraryFacetValues, cancellationToken, json =>
        {
            json.WriteString("library_id", libraryId);
            json.WriteString("collection_id", collectionId);
            json.WriteBoolean("user_collection", userCollection);
            json.WriteString("personal_list", personalList);
        });
    }
}
