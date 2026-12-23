using Bale.Core.Api;
using Bale.Core.Api.Models;
using Bale.Core.Browse;
using Bale.Core.Text;
using SectionsScope = Bale.Core.Api.Api.V2.Profile.Sections;
using SettingsScope = Bale.Core.Api.Api.V2.Profile.Sections.Settings;

namespace Bale.Core.Settings.HomeSections;

/// <summary>The two reads the editor starts from (silo-apple APIv2ProfileLayoutRead): rows in display order and the saved overrides.</summary>
public sealed record ProfileLayoutRead(IReadOnlyList<ProfileSectionRow> Rows, IReadOnlyList<SectionOverrideEntry> Saved);

/// <summary>One recipe preset the Add row picker offers, under its category heading.</summary>
public sealed record RecipeChoice(string Group, string SectionType, string Key, string Title, string Description, string? Config);

/// <summary>A personal or server collection the Add row picker offers.</summary>
public sealed record CollectionChoice(string CollectionId, string Title, bool IsUserCollection, string Detail);

/// <summary>Everything the Add row picker lists (TVHomeCustomizeOverlay's sources: Rows, Your Collections, Server Collections).</summary>
public sealed record AddRowCatalog(IReadOnlyList<RecipeChoice> Recipes, IReadOnlyList<CollectionChoice> Personal, IReadOnlyList<CollectionChoice> Server);

/// <summary>
/// The acting profile's Home layout on the server (silo-apple APIv2Client+ProfileSections.swift):
/// <c>/api/v2/profile/sections/settings</c> and <c>/api/v2/profile/sections</c> with scope home, and the recipe gallery
/// <c>/api/v2/sections/recipes</c>. Nothing is stored on the device.
/// </summary>
public sealed class HomeSectionsFeed(SiloApiClient api, GridFeed grids)
{
    public async Task<ProfileLayoutRead> LoadAsync(CancellationToken cancellationToken = default)
    {
        var rows = api.Api.V2.Profile.Sections.Settings.GetAsync(config =>
            config.QueryParameters.Scope = SettingsScope.GetScopeQueryParameterType.Home, cancellationToken);
        var saved = api.Api.V2.Profile.Sections.GetAsync(config =>
            config.QueryParameters.Scope = SectionsScope.GetScopeQueryParameterType.Home, cancellationToken);
        var read = (await rows.ConfigureAwait(false))?.Items ?? [];
        var overrides = (await saved.ConfigureAwait(false))?.Items ?? [];
        var rowConfigs = SectionConfig.CanonicalAll(read.Select(row => SectionConfig.WireJson(row.Config?.AdditionalData)).ToArray());
        var mapped = read.Select((row, index) => Row(row, rowConfigs[index])).ToList();
        // APIv2Client.profileSectionSettings: a row without an id, or a repeated id, can't be saved back safely.
        if (mapped.Any(row => row.Id.Length == 0) || mapped.Select(row => row.Id).Distinct(StringComparer.Ordinal).Count() != mapped.Count)
            throw new InvalidDataException("The server's Home layout has rows without a unique id.");
        ProfileSectionRow.LoadFacts(mapped);
        var configs = SectionConfig.CanonicalAll(overrides.Select(entry => SectionConfig.WireJson(entry.Config?.AdditionalData))
            .Concat(overrides.Select(entry => SectionConfig.WireJson(entry.UserConfig?.AdditionalData))).ToArray());
        return new ProfileLayoutRead(mapped,
            overrides.Select((entry, index) => Override(entry, configs[index], configs[overrides.Count + index])).ToList());
    }

    /// <summary>PUT: <paramref name="overrides"/> becomes the profile's whole override set for Home.</summary>
    public Task SaveAsync(IReadOnlyList<SectionOverrideEntry> overrides, CancellationToken cancellationToken = default) =>
        api.Api.V2.Profile.Sections.PutAsync(new SectionOverrideSet { Overrides = overrides.Select(Write).ToList() },
            config => config.QueryParameters.Scope = SectionsScope.PutScopeQueryParameterType.Home, cancellationToken);

    /// <summary>DELETE: drops every saved override for Home, restoring the server's default layout.</summary>
    public Task ResetAsync(CancellationToken cancellationToken = default) =>
        api.Api.V2.Profile.Sections.DeleteAsync(config =>
            config.QueryParameters.Scope = SectionsScope.DeleteScopeQueryParameterType.Home, cancellationToken);

    /// <summary>
    /// The picker's sources, read together (HomeSectionsEditorModel.loadPickerCatalogIfNeeded). A failed recipe read
    /// falls back to the curated list; failed collection reads leave their lists empty.
    /// </summary>
    public async Task<AddRowCatalog> AddRowCatalogAsync(CancellationToken cancellationToken = default)
    {
        var recipes = RecipesAsync(cancellationToken);
        var personal = PersonalAsync(cancellationToken);
        var server = ServerCollectionsAsync(cancellationToken);
        var personalList = await personal.ConfigureAwait(false);
        var own = personalList.Select(choice => choice.CollectionId).ToHashSet(StringComparer.Ordinal);
        // A household-shared personal collection also appears in a library's list; keep the profile's own once.
        var serverList = (await server.ConfigureAwait(false))
            .Where(choice => !(choice.IsUserCollection && own.Contains(choice.CollectionId)))
            .DistinctBy(choice => (choice.IsUserCollection, choice.CollectionId))
            .OrderBy(choice => choice.Title, StringComparer.CurrentCultureIgnoreCase).ToList();
        return new AddRowCatalog(await recipes.ConfigureAwait(false), personalList, serverList);
    }

    private async Task<IReadOnlyList<RecipeChoice>> RecipesAsync(CancellationToken cancellationToken)
    {
        try
        {
            var catalog = await api.Api.V2.Sections.Recipes.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            var choices = RecipeChoices(catalog?.Categories ?? []);
            return choices.Count > 0 ? choices : CuratedRecipes;
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
        catch (Exception) { return CuratedRecipes; }
    }

    private async Task<IReadOnlyList<CollectionChoice>> PersonalAsync(CancellationToken cancellationToken)
    {
        try
        {
            var response = await api.Api.V2.Collections.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            return (response?.Items ?? []).Where(item => !string.IsNullOrEmpty(item.Id))
                .Select(item => new CollectionChoice(item.Id!, item.Name ?? string.Empty, true,
                    item.ItemCount is { } count and > 0 ? CountFormat.Noun((int)count, "title", "titles") : string.Empty))
                .ToList();
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
        catch (Exception) { return []; }
    }

    private async Task<IReadOnlyList<CollectionChoice>> ServerCollectionsAsync(CancellationToken cancellationToken)
    {
        try
        {
            var response = await api.Api.V2.User.Libraries.GetAsync(cancellationToken: cancellationToken).ConfigureAwait(false);
            var shown = (response?.Items ?? []).Where(library => !string.IsNullOrEmpty(library.Id)
                && BrowseFeed.IsVisibleTvType(library.Type, showAudiobooks: true)).ToList();
            var reads = shown.Select(async library =>
            {
                try
                {
                    using var page = await grids.CollectionsAsync(library.Id!, cancellationToken: cancellationToken).ConfigureAwait(false);
                    var choices = new List<CollectionChoice>();
                    for (var i = 0; page.Cards?.Card(i) is { } card; i++)
                    {
                        if (card.Collection is { Id.Length: > 0 } collection)
                            choices.Add(new(collection.Id, card.Title, collection.UserCollection, library.Name ?? string.Empty));
                    }
                    return choices;
                }
                catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
                catch (Exception) { return []; }
            });
            return (await Task.WhenAll(reads).ConfigureAwait(false)).SelectMany(list => list).ToList();
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
        catch (Exception) { return []; }
    }

    /// <summary>
    /// TVHomeCustomizeOverlay.recipesGrid: presets of the recipes a profile may add, deduplicated by key, grouped under
    /// the official headings in their order, other categories after them by name. Collections have their own lists;
    /// admin-only, custom filter and Next Up recipes are not offered.
    /// </summary>
    public static IReadOnlyList<RecipeChoice> RecipeChoices(IEnumerable<RecipeCategory> categories)
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        var buckets = new Dictionary<string, List<RecipeChoice>>(StringComparer.Ordinal);
        foreach (var category in categories)
        {
            var group = GroupTitle(category.Category ?? string.Empty);
            foreach (var recipe in category.Recipes ?? [])
            {
                if (recipe.AdminOnly == true || recipe.Type is null or "collection" or "collection_posters" or "custom_filter" or "next_up")
                    continue;
                foreach (var preset in recipe.Presets ?? [])
                {
                    if (string.IsNullOrEmpty(preset.Key) || !seen.Add(preset.Key)) continue;
                    if (!buckets.TryGetValue(group, out var list)) buckets[group] = list = [];
                    list.Add(new RecipeChoice(group, recipe.Type, preset.Key, preset.DisplayName ?? preset.Key,
                        preset.DescriptionShort ?? string.Empty, SectionConfig.WireJson(preset.DefaultParams?.AdditionalData)));
                }
            }
        }
        var order = GroupOrder.Where(buckets.ContainsKey)
            .Concat(buckets.Keys.Where(key => !GroupOrder.Contains(key)).Order(StringComparer.CurrentCulture));
        var choices = order.SelectMany(key => buckets[key]).ToList();
        var configs = SectionConfig.CanonicalAll(choices.Select(choice => choice.Config).ToArray());
        return choices.Select((choice, index) => choice with { Config = configs[index] is "{}" ? null : configs[index] }).ToList();
    }

    private static readonly string[] GroupOrder = ["Keep Watching", "What's New", "Popular", "For You", "Moods & Discovery"];

    /// <summary>SectionRecipePresentation.categoryTitle (English strings of home.addRow.group*).</summary>
    public static string GroupTitle(string category) => category.ToLowerInvariant() switch
    {
        "keep_watching" or "personal" or "watch_activity" => "Keep Watching",
        "whats_new" or "library_staples" or "new" or "fresh" => "What's New",
        "popular" or "trending" or "community" or "social" => "Popular",
        "for_you" or "personalized" or "recommendations" => "For You",
        "moods" or "mood" or "discovery" or "curated" or "seasonal" or "editorial" => "Moods & Discovery",
        "hand_picked" => "Your Collections",
        _ => string.Join(' ', category.Split('_', StringSplitOptions.RemoveEmptyEntries)
            .Select(word => char.ToUpperInvariant(word[0]) + word[1..].ToLowerInvariant())),
    };

    /// <summary>APIv2RecipeCatalog.curatedFallback: built-in recipes used when the gallery can't be read.</summary>
    public static IReadOnlyList<RecipeChoice> CuratedRecipes { get; } =
    [
        new("Keep Watching", "continue_watching", "continue_watching", "Continue Watching", "Pick up movies and episodes where you left off.", null),
        new("Keep Watching", "watchlist", "watchlist", "My Watchlist", "Titles you saved to watch later.", null),
        new("Keep Watching", "favorites", "favorites", "Favorites", "Movies and shows you've hearted.", null),
        new("What's New", "recently_added", "recently_added", "Recently Added", "Newest additions across your libraries.", null),
        new("What's New", "recently_released", "recently_released", "Recently Released", "Fresh theatrical and streaming releases in your library.", null),
        new("Popular", "trending_on_server", "trending_on_server", "Trending on Server", "What people on this server are watching right now.", null),
        new("Popular", "most_watched", "most_watched", "Most Watched", "All-time favorites with the most plays on this server.", null),
        new("For You", "recommended_for_you", "recommended_for_you", "Recommended for You", "Tailored picks based on your watch history.", null),
        new("For You", "because_you_watched", "because_you_watched", "Because You Watched", "Similar titles inspired by something you recently enjoyed.", null),
    ];

    public static ProfileSectionRow Row(ProfileSectionSetting setting) =>
        Row(setting, SectionConfig.FromWire(setting.Config?.AdditionalData));

    private static ProfileSectionRow Row(ProfileSectionSetting setting, string? config) =>
        new(setting.Id ?? string.Empty, setting.SectionType ?? string.Empty, setting.Title ?? string.Empty)
        {
            DefaultTitle = setting.DefaultTitle ?? string.Empty,
            Featured = setting.Featured ?? false,
            ItemLimit = setting.ItemLimit ?? 20,
            Hidden = setting.Hidden ?? false,
            IsCustom = setting.IsCustom ?? false,
            Customized = setting.Customized ?? false,
            Position = setting.Position ?? 0,
            Config = config,
        };

    public static SectionOverrideEntry Override(SectionOverride entry) =>
        Override(entry, SectionConfig.FromWire(entry.Config?.AdditionalData), SectionConfig.FromWire(entry.UserConfig?.AdditionalData));

    private static SectionOverrideEntry Override(SectionOverride entry, string? config, string? userConfig) =>
        new(entry.Id ?? string.Empty, entry.SectionId ?? string.Empty, entry.Position, entry.Hidden ?? false)
        {
            Removed = entry.Removed ?? false,
            SectionType = entry.SectionType ?? string.Empty,
            Title = entry.Title ?? string.Empty,
            Featured = entry.Featured,
            ItemLimit = entry.ItemLimit,
            IsUserAdded = entry.IsUserAdded ?? false,
            UserSectionType = entry.UserSectionType ?? string.Empty,
            UserTitle = entry.UserTitle ?? string.Empty,
            Config = config,
            UserConfig = userConfig,
        };

    /// <summary>
    /// APIv2SectionOverride.encode: only the write schema's members (it rejects unknown ones, so read-only timestamps
    /// are never sent), no empty section_id, and no config object when none is saved ("{}" would save an empty one).
    /// </summary>
    public static SectionOverrideWrite Write(SectionOverrideEntry entry) => new()
    {
        Id = entry.Id,
        SectionId = entry.SectionId.Length > 0 ? entry.SectionId : null,
        Position = entry.Position,
        Hidden = entry.Hidden,
        Removed = entry.Removed,
        SectionType = entry.SectionType,
        Title = entry.Title,
        Featured = entry.Featured,
        ItemLimit = entry.ItemLimit,
        IsUserAdded = entry.IsUserAdded,
        UserSectionType = entry.UserSectionType,
        UserTitle = entry.UserTitle,
        Config = SectionConfig.ToWire(entry.Config) is { } config ? new SectionOverrideWrite_config { AdditionalData = config } : null,
        UserConfig = SectionConfig.ToWire(entry.UserConfig) is { } user ? new SectionOverrideWrite_user_config { AdditionalData = user } : null,
    };
}
