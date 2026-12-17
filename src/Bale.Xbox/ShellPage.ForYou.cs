using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

/// <summary>TVTopMenuBar.swift's For You dropdown, sharing the library cascade's dwell and Back path. Its rows are data
/// (<see cref="ForYouRows"/>), drawn by native/bale-ui and keyed by the shell model.</summary>
public sealed partial class ShellPage
{
    /// <summary>TVTopMenuBar.swift:1220-1241: Watchlist, Favorites, Recommendations, in this order.</summary>
    private static readonly (string Kind, string Title)[] ForYouRows =
        [("watchlist", "Watchlist"), ("favorites", "Favorites"), ("recommendations", "Recommendations")];

    /// <summary>A For You row chosen.</summary>
    private void ChooseForYou(string kind)
    {
        if (_panelTab is not { Page: "foryou" } tab) return;
        // TvMainShell.kt moveFocusToContent parks a failed/loading handover on the selected
        // tab. Give the collapsing dropdown that successor until the first card can claim focus.
        FocusAfterCascadeDismiss(_panelTab);
        if (kind == "recommendations") Select(tab);
        else ShowForYouSavedList(tab, kind);
    }

    private void ShowForYouSavedList(TabView tab, string kind, bool fallback = false)
    {
        if (Session.Client is not { } client) return;
        // TvMainShell.kt openForYou(selection): replace the For You ROOT, not the outer journal.
        // TvPersonalScreens.kt shares saved-list sort/filter selections with the profile routes.
        _selected = tab;
        _searchSelected = false;
        UpdateChecked();
        ClosePanels();
        if (ContentFrame.Content is CatalogGridPage existing && existing.EnterInlinePersonal(kind, fallback)) return;
        if (ContentFrame.Content is RustGridPage rust && rust.EnterInlinePersonal(kind, fallback)) return;
        var source = PersonalSource(kind, client);
        if (kind == "favorites") source = source.ForInlineFavorites();
        ShowContent(GridPages.For(source), new CatalogGridEntry(source, client)
        {
            InlinePersonal = true,
            SavedListFallback = fallback,
        });
    }

    internal void ShowForYouWatchlistFallback(Page feed)
    {
        // TvRecommendationsScreen.kt: only a successful, empty visible feed chooses Watchlist.
        // Like TvForYouEntryRequest.kt's sequence guard, an old feed must never override a newer
        // dropdown/tab selection, nor navigate while the shell is covered by a secondary route.
        if (!ReferenceEquals(Current, this) || _searchSelected || _selected is not { Page: "foryou" } tab
            || !ReferenceEquals(ContentFrame.Content, feed)) return;
        ShowForYouSavedList(tab, "watchlist", fallback: true);
    }

    private void OpenForYouCascade(TabView tab)
    {
        ClosePanels();
        _panelTab = tab;
        _forYouMenuOpen = true;
        UpdateTopBarFocus();
    }
}
