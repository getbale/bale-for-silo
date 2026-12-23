using System.Globalization;
using Bale.Core.Browse;
using Bale.Core.Native;
using Bale.Core.Text;

namespace Bale.Core.People;

/// <summary>PersonHeader in TvPersonDetailScreen.kt; no homepage/provider badges are shown on TV.</summary>
public sealed record PersonProfile(string Id, string Name, Uri? PhotoUrl, string? Bio, DateOnly? BirthDate, DateOnly? DeathDate, string? Birthplace)
{
    public string Initials => string.Concat(Name.Split(' ', StringSplitOptions.RemoveEmptyEntries).Take(2).Select(word => char.ToUpperInvariant(word[0]))) is { Length: > 0 } initials ? initials : "?";

    public IReadOnlyList<string> Metadata(DateOnly today)
    {
        var badges = new List<string>();
        var english = CultureInfo.GetCultureInfo("en-US");
        if (BirthDate is { } birth)
        {
            badges.Add("Born " + birth.ToString("MMM d, yyyy", english));
        }

        var age = Age(BirthDate, DeathDate ?? today);
        if (DeathDate is { } death)
        {
            badges.Add("Died " + death.ToString("MMM d, yyyy", english) + (age is null ? string.Empty : $" (age {age})"));
        }
        else if (age is not null)
        {
            badges.Add($"{age} years old");
        }

        if (!string.IsNullOrWhiteSpace(Birthplace))
        {
            badges.Add(Birthplace.Trim());
        }

        return badges;
    }

    internal static int? Age(DateOnly? birthDate, DateOnly end)
    {
        if (birthDate is not { } birth)
        {
            return null;
        }

        var age = end.Year - birth.Year;
        if (end.Month < birth.Month || (end.Month == birth.Month && end.Day < birth.Day))
        {
            age--;
        }

        return age >= 0 ? age : null;
    }

    /// <summary>cleanPersonBio strips TMDB's Wikipedia attribution and trailing truncation markers, not genuine sentence punctuation.</summary>
    public static string? CleanBio(string? raw)
    {
        var text = raw?.Trim() ?? string.Empty;
        var attribution = text.IndexOf("Description above from the Wikipedia", StringComparison.OrdinalIgnoreCase);
        if (attribution > 0)
        {
            text = text[..attribution].Trim();
        }

        if (text.EndsWith('…') || text.EndsWith("...", StringComparison.Ordinal))
        {
            var end = text.Length;
            while (end > 0 && (text[end - 1] is '.' or '…' || char.IsWhiteSpace(text[end - 1])))
            {
                end--;
            }

            text = text[..end];
            if (text.Length > 0 && char.IsLetterOrDigit(text[^1]))
            {
                text += ".";
            }
        }

        return text.Length > 0 ? text : null;
    }
}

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
