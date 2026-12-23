using Bale.Core.Browse;
using Bale.Core.Native;
using Bale.Core.Text;

namespace Bale.Core.People;

public sealed record PersonMediaFilter(string Label, string? Type)
{
    public static PersonMediaFilter All { get; } = new("All", null);
    public static PersonMediaFilter Movies { get; } = new("Movies", "movie");
    public static PersonMediaFilter Series { get; } = new("Series", "series");
    public static PersonMediaFilter Audiobooks { get; } = new("Audiobooks", "audiobook");
    public static PersonMediaFilter Music { get; } = new("Music", "music");
    public static IReadOnlyList<PersonMediaFilter> Choices { get; } = [All, Movies, Series, Audiobooks, Music];
}

/// <param name="ShowAudiobooks">The same for every page of a filter: a continuation belongs to it.</param>
public sealed record PersonWorksRequest(PersonMediaFilter Filter, bool ShowAudiobooks, GridRequest Read);

/// <summary>TvPersonDetailViewModel's filter generation fence, retryable paging and deduplicated filmography.</summary>
public sealed class PersonWorks() : GridList(BaleCoreGridList.Open())
{
    private string? _error;
    private bool _showAudiobooks;

    public PersonMediaFilter Filter { get; private set; } = PersonMediaFilter.All;
    public string? Error => State.Failed is null ? null : _error;
    public long Total { get; private set; }
    /// <summary>Grouped thousands (Android b2b0fb565: library.titleCount / titleCountMore).</summary>
    public string? CountLabel => Total > 0 ? CountFormat.Noun(Total, "title", "titles")
        : Count == 0 ? null : HasMore ? $"{CountFormat.Grouped(Count)}+ titles" : CountFormat.Noun(Count, "title", "titles");

    public PersonWorksRequest Begin(PersonMediaFilter filter, bool showAudiobooks)
    {
        Filter = filter;
        _showAudiobooks = showAudiobooks;
        Total = 0;
        return new PersonWorksRequest(filter, showAudiobooks, ReadFirst(keep: false));
    }

    public PersonWorksRequest? BeginMore(bool retry = false) => ReadNext(retry) is { } read ? new(Filter, _showAudiobooks, read) : null;

    public bool Apply(PersonWorksRequest request, GridPageResult page)
    {
        if (!Accept(request.Read, page)) return false;
        Total = page.Total ?? 0;
        _error = "Couldn't load more works. Try again.";
        return true;
    }

    public bool Fail(PersonWorksRequest request)
    {
        if (!AcceptFailure(request.Read)) return false;
        _error = "Couldn't load works. Try again.";
        return true;
    }
}
