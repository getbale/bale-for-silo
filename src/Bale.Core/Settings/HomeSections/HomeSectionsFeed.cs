using Bale.Core.Native;
using Bale.Core.Text;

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
/// The acting profile's Home layout on the server (silo-apple APIv2Client+ProfileSections.swift), read and saved by Rust
/// (settings_calls/home_rows.rs), and what a new row can be (row_choices.rs). Nothing is stored on the device.
/// </summary>
public sealed class HomeSectionsFeed
{
    private readonly BaleCoreApi _native;

    internal HomeSectionsFeed(BaleCoreApi native) => _native = native;

    /// <exception cref="InvalidDataException">A row has no id of its own, so the layout couldn't be saved back safely.</exception>
    public async Task<ProfileLayoutRead> LoadAsync(CancellationToken cancellationToken = default)
    {
        var layout = await _native.CallAsync("home_rows.load", BaleCoreApiJson.Default.ProfileLayoutRead, cancellationToken).ConfigureAwait(false);
        ProfileSectionRow.LoadFacts(layout.Rows);
        return layout;
    }

    /// <summary><paramref name="overrides"/> becomes the profile's whole override set for Home.</summary>
    public Task SaveAsync(IReadOnlyList<SectionOverrideEntry> overrides, CancellationToken cancellationToken = default) =>
        _native.RunAsync("home_rows.save", cancellationToken,
            json => json.Records("overrides", overrides, BaleCoreApiJson.Default.SectionOverrideEntry));

    /// <summary>Drops every saved override for Home, restoring the server's default layout.</summary>
    public Task ResetAsync(CancellationToken cancellationToken = default) => _native.RunAsync("home_rows.reset", cancellationToken, _ => { });

    /// <summary>
    /// The picker's sources, read together (HomeSectionsEditorModel.loadPickerCatalogIfNeeded). A failed recipe read
    /// falls back to the curated list; failed collection reads leave their lists empty.
    /// </summary>
    public async Task<AddRowCatalog> AddRowCatalogAsync(CancellationToken cancellationToken = default)
    {
        RowChoicesAnswer choices;
        try
        {
            choices = await _native.CallAsync("home_rows.choices", BaleCoreApiJson.Default.RowChoicesAnswer, cancellationToken).ConfigureAwait(false);
        }
        catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested) { throw; }
        // Only a login that can't be renewed fails all of them.
        catch (Exception) { return new AddRowCatalog(CuratedRecipes, [], []); }
        var otherRecipes = choices.OtherRecipes.GroupBy(choice => choice.Group).OrderBy(group => group.Key, StringComparer.CurrentCulture);
        return new AddRowCatalog(
            choices.Recipes.Concat(otherRecipes.SelectMany(group => group)).ToList(),
            choices.Own.Select(item => new CollectionChoice(item.Id, item.Name, true,
                item.ItemCount > 0 ? CountFormat.Noun(item.ItemCount, "title", "titles") : string.Empty)).ToList(),
            choices.Server.OrderBy(choice => choice.Title, StringComparer.CurrentCultureIgnoreCase).ToList());
    }

    /// <summary>APIv2RecipeCatalog.curatedFallback: built-in recipes used when the gallery can't be read.</summary>
    public static IReadOnlyList<RecipeChoice> CuratedRecipes => BaleCoreHomeSections.CuratedRecipes();
}
