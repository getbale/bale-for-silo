using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;

namespace Bale.Xbox;

/// <summary>TVTopMenuBar.swift's For You dropdown, sharing the library cascade's dwell and Back path.</summary>
public sealed partial class ShellPage
{
    private void InitializeForYouCascade()
    {
        ForYouPanel.PreviewKeyDown += OnForYouCascadeKeyDown;
        ForYouPanel.Selected += kind =>
        {
            if (_panelTab?.DataContext is not TabView { Page: "foryou" } tab) return;
            // TvMainShell.kt moveFocusToContent parks a failed/loading handover on the selected
            // tab. Give the collapsing dropdown that successor until the first card can claim focus.
            FocusAfterCascadeDismiss(_panelTab);
            if (kind == "recommendations") Select(tab);
            else ShowForYouSavedList(tab, kind);
        };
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
#if DEBUG_SERVER
        if (ContentFrame.Content is RustGridPage rust && rust.EnterInlinePersonal(kind, fallback)) return;
#endif
        var source = PersonalSource(kind, client);
        if (kind == "favorites") source = source.ForInlineFavorites();
        ShowContent(GridPages.For(source), new CatalogGridEntry(source, client)
        {
            InlinePersonal = true,
            SavedListFallback = fallback,
        });
    }

    internal void ShowForYouWatchlistFallback(BrowsePage feed)
    {
        // TvRecommendationsScreen.kt: only a successful, empty visible feed chooses Watchlist.
        // Like TvForYouEntryRequest.kt's sequence guard, an old feed must never override a newer
        // dropdown/tab selection, nor navigate while the shell is covered by a secondary route.
        if (!ReferenceEquals(Current, this) || _searchSelected || _selected is not { Page: "foryou" } tab
            || !ReferenceEquals(ContentFrame.Content, feed)) return;
        ShowForYouSavedList(tab, "watchlist", fallback: true);
    }

    private void OpenForYouCascade(Control tabButton)
    {
        ClosePanels();
        _panelTab = tabButton;
        var (left, centerX) = CascadePlacement(tabButton, ForYouPanel.Width);
        ForYouPanel.Margin = new Thickness(left, 66, 0, 0);
        _forYouMenu.Open(centerX);
        UpdateTopBarFocus();
        tabButton.XYFocusDown = ForYouPanel.EntryTarget;
    }

    private void FocusForYouCascadeEntry()
    {
        var tab = _panelTab;
        FocusRetry.Until(ForYouPanel, () => !CascadeEntryPending(tab) || ForYouPanel.FocusEntry());
    }

    private void OnForYouCascadeKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key is VirtualKey.GamepadMenu or VirtualKey.Application)
        {
            e.Handled = true;
            DismissCascade();
            return;
        }

        if (e.Key is VirtualKey.Left or VirtualKey.Right or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadDPadRight
            or VirtualKey.GamepadLeftThumbstickLeft or VirtualKey.GamepadLeftThumbstickRight)
        {
            e.Handled = true;
            return;
        }

        var step = e.Key switch
        {
            VirtualKey.Up or VirtualKey.GamepadDPadUp or VirtualKey.GamepadLeftThumbstickUp => -1,
            VirtualKey.Down or VirtualKey.GamepadDPadDown or VirtualKey.GamepadLeftThumbstickDown => 1,
            _ => 0,
        };
        if (step == 0) return;
        e.Handled = true;
        var buttons = ForYouPanel.Rows;
        var focused = FocusManager.GetFocusedElement();
        var index = Array.FindIndex(buttons, button => ReferenceEquals(button, focused));
        if (index < 0) return;
        var target = index + step;
        if (target < 0) DismissCascade();
        else if (target >= buttons.Length) DismissCascade(toContent: true);
        else buttons[target].Focus(FocusState.Programmatic);
    }
}
