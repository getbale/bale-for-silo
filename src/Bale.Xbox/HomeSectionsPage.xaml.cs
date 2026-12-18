using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Settings.HomeSections;
using Bale.Core.Text;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Navigation;

namespace Bale.Xbox;

/// <summary>
/// Customize Home (ui-pages.md B.2 item 8, Home sections; owner 12-08; tvOS TVHomeCustomizeOverlay.swift and
/// HomeSectionsEditorModel.swift). The layout is the profile's, saved on the Silo server (scope home), so it follows the
/// profile to every device; nothing is kept on this Xbox. One column of row cards, visible rows first, then the hidden
/// group. At rest Up/Down move focus, Select grabs a row, Right opens its options; grabbed, Up/Down move it within the
/// visible group, Select places it, Back puts it back. Back or Done saves once (ProfileHomeLayout's rule) and leaves; a
/// failed save keeps the page open with an error on the hint line. Directions, Select and Back only. native/bale-ui draws
/// the page and moves its focus (HomeSectionsPage.RustV2.cs); this page keeps the editor, the modes and the saving.
/// </summary>
public sealed partial class HomeSectionsPage : Page, IBackHandler, IRestoresFocus
{
    private enum Mode { Loading, Rest, Grabbed, Options, Picker, Busy }

    /// <summary>The pills, in their order on screen.</summary>
    private enum Pill { Add, Options, Done }

    private const string RestHint = "Select to move this row · Right for row options · Back when done";
    private const string GrabbedHint = "Up or Down to move · Select to place · Back to cancel";
    private const string PanelHint = "Select to choose · Back to close";

    private static readonly HomeSectionsLayout Layout = HomeSectionsLayout.Xbox;
    private static LayoutTokens Tokens => Layout.Tokens;
    private static readonly string[] PillLabels = ["Add row", "Options", "Done"];

    private readonly Dictionary<string, RowCard> _cards = new(StringComparer.Ordinal);
    private readonly Dictionary<string, MediaRow> _previews = new(StringComparer.Ordinal);

    private SiloClient? _client;
    private string? _profileId;
    private HomeSectionsEditor? _editor;
    private CancellationTokenSource? _work;
    private Mode _mode = Mode.Loading;
    private IReadOnlyList<ProfileSectionRow>? _beforeGrab;
    private string? _focusedId;
    private Pill? _lastPill;
    // The pill a panel returns focus to (Add row, Options); null: the focused row.
    private Pill? _panelReturn;
    private string? _error;
    private bool _active;
    private bool _backPressed;
    // The message line over the list (loading, load error, no rows); null when it doesn't show.
    private string? _message;
    private string _hiddenHeading = string.Empty;
    // The hint line's text while loading or busy (Loading rows you can add…, Saving…, Resetting…).
    private string _busyHint = string.Empty;

    public HomeSectionsPage()
    {
        InitializeComponent();
        UseLayoutRounding = false;
        Root.Background = new SolidColorBrush(LayoutV2.FromArgb(LayoutColors.PageBackground));
        AccentGradient.Attach(Root);
        InitRust();
        Loaded += (_, _) => RestoreFocus();
        ResetPrompt.Confirmed += () => _ = ResetAsync();
        ResetPrompt.Dismissing += () =>
        {
            if (ResetPrompt.RustShown) Host.Focus(FocusState.Programmatic);
        };
        ResetPrompt.Dismissed += () => FocusPill(Pill.Options);
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        _active = true;
        _client = Session.Client;
        _profileId = _client?.ProfileId;
        SyncRust();
        _ = LoadAsync();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _active = false;
        _work?.Cancel();
        _rustPanel?.Hide();
        CloseRust();
        _failure.Hide();
        base.OnNavigatedFrom(e);
    }

    private bool Owns => _active && ReferenceEquals(Frame?.Content, this) && _client is not null
        && ReferenceEquals(_client, Session.Client) && _client.ProfileId == _profileId;

    // ---------- Loading ----------

    private async Task LoadAsync()
    {
        if (_client is not { } client) return;
        _work?.Cancel();
        using var work = new CancellationTokenSource();
        _work = work;
        _message = "Loading Home rows…";
        SetMode(Mode.Loading);
        if (HomeRowsSnapshot.TryGet(client, out var shown)) Preview(shown);
        else _ = PreviewAsync(client, work.Token);
        try
        {
            var read = await client.HomeSections.LoadAsync(work.Token);
            if (!Owns || work.IsCancellationRequested) return;
            _editor = new HomeSectionsEditor(read.Rows, read.Saved);
            _error = null;
            _message = null;
            SetMode(Mode.Rest);
            Rebuild();
            FocusFirstRow();
        }
        catch (OperationCanceledException) when (work.IsCancellationRequested) { }
        catch (Exception error)
        {
            if (!Owns || work.IsCancellationRequested) return;
            Log.Error("Home sections load", error);
            _message = "Couldn’t load your Home rows. Try again when the server is reachable.";
            SetMode(Mode.Rest);
            FocusPill(Pill.Done);
        }
        finally { if (ReferenceEquals(_work, work)) _work = null; }
    }

    // Counts and thumbnails come from Home's own rows; the editor works without them.
    private async Task PreviewAsync(SiloClient client, CancellationToken cancellation)
    {
        try
        {
            var rows = await client.Browse.LoadHomeAsync(LayoutV2.LandingArtwork, cancellation);
            if (!Owns || cancellation.IsCancellationRequested) return;
            HomeRowsSnapshot.Remember(client, _profileId, rows);
            Preview(rows);
        }
        catch (Exception error) when (error is not OperationCanceledException)
        {
            Log.Info($"Home sections preview read failed type={error.GetType().Name}");
        }
        catch (OperationCanceledException) { }
    }

    private void Preview(IReadOnlyList<MediaRow> rows)
    {
        foreach (var row in rows) _previews[row.Id] = row;
        foreach (var (id, card) in _cards)
            if (_previews.TryGetValue(id, out var preview)) card.SetPreview(preview);
        SendRust();
    }

    // ---------- Rows ----------

    private void Rebuild()
    {
        if (_editor is not { } editor) return;
        var display = editor.DisplayRows;
        var visible = editor.VisibleRows.Count;
        var ids = display.Select(row => row.Id).ToHashSet(StringComparer.Ordinal);
        foreach (var gone in _cards.Keys.Where(id => !ids.Contains(id)).ToList()) _cards.Remove(gone);

        if (visible < display.Count) _hiddenHeading = $"HIDDEN ({display.Count - visible})";
        foreach (var row in display)
        {
            if (!_cards.TryGetValue(row.Id, out var card))
            {
                card = new RowCard(row.Id);
                _cards[row.Id] = card;
                if (_previews.TryGetValue(row.Id, out var preview)) card.SetPreview(preview);
            }
            card.Update(row);
        }
        if (display.Count == 0) _message = "No rows on this page yet. Select Add row to add your first row.";
        else if (_mode != Mode.Loading) _message = null;
        SendRust();
    }

    private void FocusFirstRow()
    {
        if (_editor?.DisplayRows.FirstOrDefault() is { } first && _cards.ContainsKey(first.Id)) FocusCard(first.Id);
        else FocusPill(Pill.Add);
    }

    private void FocusCard(string id)
    {
        if (!_cards.TryGetValue(id, out var card)) return;
        _focusedId = id;
        FocusRustCard(card);
    }

    private void FocusPill(Pill pill)
    {
        _lastPill = pill;
        FocusRustPill(pill);
    }

    private void OnCardSelected(RowCard card, double? rowTop)
    {
        if (!Owns || _editor is null) return;
        if (_mode == Mode.Grabbed)
        {
            Place();
            return;
        }
        if (_mode != Mode.Rest) return;
        // A hidden row has no place in the visible order: Select opens its options (Show row, Move to top).
        if (card.Row.Hidden)
        {
            OpenRowOptions(card, rowTop);
            return;
        }
        _beforeGrab = _editor.Rows;
        SetMode(Mode.Grabbed);
    }

    private void Place()
    {
        _beforeGrab = null;
        SetMode(Mode.Rest);
    }

    private void CancelGrab()
    {
        if (_beforeGrab is { } before) _editor?.Restore(before);
        _beforeGrab = null;
        SetMode(Mode.Rest);
        var id = _focusedId;
        Rebuild();
        if (id is not null) FocusCard(id);
    }

    private void MoveGrabbed(int step)
    {
        if (_editor is null || _focusedId is not { } id || !_editor.Move(id, step)) return;
        Rebuild();
        FocusCard(id);
    }

    // ---------- Options panels ----------

    private void OpenRowOptions(RowCard card, double? rowTop)
    {
        if (_editor is null || _mode != Mode.Rest) return;
        var row = card.Row;
        var visible = _editor.VisibleRows;
        var items = new List<PanelEntry>
        {
            new(row.Hidden ? "Show row" : "Hide row", () => Edit(row.Id, editor => editor.SetHidden(row.Id, !row.Hidden))),
        };
        if (row.Hidden || visible.FirstOrDefault()?.Id != row.Id)
            items.Add(new("Move to top", () => Edit(row.Id, editor => editor.MoveToTop(row.Id))));
        if (!row.Hidden && visible.LastOrDefault()?.Id != row.Id)
            items.Add(new("Move to bottom", () => Edit(row.Id, editor => editor.MoveToBottom(row.Id))));
        if (row.IsCustom)
            items.Add(new("Delete row", () => Edit(null, editor => editor.RemoveCustom(row.Id)), Destructive: true));
        ShowPanel(null, items, Mode.Options, rowTop);
    }

    private void OpenPageOptions()
    {
        if (_mode != Mode.Rest || _client is null) return;
        ShowPanel(Pill.Options, new PanelEntry[] { new("Reset to server default", () =>
        {
            ClosePanel(focusReturn: false);
            // TVHomeCustomizeOverlay: the reset confirms first (home.customize.resetConfirm*).
            ResetPrompt.Show("Reset to Server Default?",
                "This restores the server’s default rows and order for your profile.", "Reset Layout");
            SendRust();
        }, Destructive: true) }, Mode.Options, rowTop: null);
    }

    private async Task OpenPickerAsync()
    {
        if (_mode != Mode.Rest || _editor is null || _client is not { } client) return;
        _busyHint = "Loading rows you can add…";
        SetMode(Mode.Busy);
        AddRowCatalog catalog;
        try { catalog = await client.HomeSections.AddRowCatalogAsync(); }
        catch (Exception error)
        {
            Log.Error("Home sections picker", error);
            catalog = new AddRowCatalog(HomeSectionsFeed.CuratedRecipes, [], []);
        }
        if (!Owns || _editor is not { } editor) return;
        SetMode(Mode.Rest);

        // TVHomeCustomizeOverlay's sources: the recipe gallery by category, then Your Collections, Server Collections.
        var items = new List<PanelEntry>();
        string? group = null;
        foreach (var recipe in catalog.Recipes)
        {
            if (recipe.Group != group) items.Add(new(group = recipe.Group, Heading: true));
            var added = editor.IsRecipePresent(recipe.SectionType, recipe.Config);
            items.Add(new(recipe.Title, added ? null : () => Add(editor => editor.AddRecipe(recipe.SectionType, recipe.Title, recipe.Config)),
                added ? "Added" : recipe.Description));
        }
        AddCollections("Your Collections", catalog.Personal);
        AddCollections("Server Collections", catalog.Server);
        ShowPanel(Pill.Add, items, Mode.Picker, rowTop: null);

        void AddCollections(string heading, IReadOnlyList<CollectionChoice> collections)
        {
            if (collections.Count == 0) return;
            items.Add(new(heading, Heading: true));
            foreach (var collection in collections)
            {
                var added = editor.IsCollectionPresent(collection.CollectionId, collection.IsUserCollection);
                items.Add(new(collection.Title, added ? null : () =>
                    Add(e => e.AddCollection(collection.CollectionId, collection.Title, collection.IsUserCollection)),
                    added ? "Added" : collection.Detail));
            }
        }
    }

    private sealed record PanelEntry(string Label, Action? Act = null, string? Detail = null,
        bool Destructive = false, bool Heading = false);

    private void ClosePanel(bool focusReturn = true)
    {
        if (_rustPanel is { IsOpen: true } panel)
            panel.Hide(Host);
        SetMode(Mode.Rest);
        if (!focusReturn) return;
        if (_panelReturn is Pill.Add or Pill.Options) FocusPill(_panelReturn.Value);
        else if (_focusedId is { } id && _cards.ContainsKey(id)) FocusCard(id);
        else FocusFirstRow();
    }

    private void Edit(string? focusId, Func<HomeSectionsEditor, bool> change)
    {
        if (_editor is not { } editor) return;
        ClosePanel(focusReturn: false);
        change(editor);
        Rebuild();
        if (focusId is not null && _cards.ContainsKey(focusId)) FocusCard(focusId);
        else FocusFirstRow();
    }

    private void Add(Func<HomeSectionsEditor, string?> add)
    {
        if (_editor is not { } editor) return;
        ClosePanel(focusReturn: false);
        var id = add(editor);
        Rebuild();
        if (id is not null && _cards.ContainsKey(id)) FocusCard(id);
        else FocusPill(Pill.Add);
    }

    // ---------- Saving and reset ----------

    private async Task SaveAndLeaveAsync()
    {
        if (_client is not { } client) return;
        if (_editor is not { HasChanges: true } editor)
        {
            Leave();
            return;
        }
        _busyHint = "Saving…";
        SetMode(Mode.Busy);
        var overrides = editor.Overrides();
        try
        {
            await client.HomeSections.SaveAsync(overrides);
            editor.MarkSaved(overrides);
            if (!Owns) return;
            Leave();
        }
        catch (Exception error)
        {
            Log.Error("Home sections save", error);
            if (!Owns) return;
            _error = "Couldn’t save your Home rows. Check the connection and try again.";
            SetMode(Mode.Rest);
            if (_focusedId is { } id && _cards.ContainsKey(id)) FocusCard(id);
            else FocusPill(Pill.Done);
        }
    }

    private void Leave()
    {
        _active = false;
        if (Frame?.CanGoBack == true) Frame.GoBack();
    }

    private async Task ResetAsync()
    {
        if (_client is not { } client || _mode != Mode.Rest) return;
        _busyHint = "Resetting…";
        SetMode(Mode.Busy);
        try
        {
            await client.HomeSections.ResetAsync();
            if (!Owns) return;
            _editor = null;
            _cards.Clear();
            await LoadAsync();
        }
        catch (Exception error)
        {
            Log.Error("Home sections reset", error);
            if (!Owns) return;
            _error = "Couldn’t reset your Home rows. Check the connection and try again.";
            SetMode(Mode.Rest);
            FocusPill(Pill.Options);
        }
    }

    // ---------- Input ----------

    public bool OnBack()
    {
#if DEBUG_SERVER
        DebugNavigationHistory.Shared.Add("back", $"Home Sections mode={_mode}");
#endif
        if (ResetPrompt.Dismiss()) return true;
        switch (_mode)
        {
            case Mode.Grabbed: CancelGrab(); break;
            case Mode.Options or Mode.Picker: ClosePanel(); break;
            case Mode.Rest or Mode.Loading: _ = SaveAndLeaveAsync(); break;
        }
        return true;
    }

    public void RestoreFocus()
    {
        if (_mode is Mode.Options or Mode.Picker) return;
        if (_failure.Focus()) return;
        if (_focusedId is { } id && _cards.ContainsKey(id)) FocusCard(id);
        else if (_editor is not null) FocusFirstRow();
        else FocusPill(_lastPill ?? Pill.Done);
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (!Owns || ResetPrompt.IsOpen) return;
        if (_rustPanel is { IsOpen: true })
        {
            e.Handled = e.Key == VirtualKey.Tab;
            return;
        }
        if (SettingsInput.IsBack(e.Key))
        {
            _backPressed = true;
            e.Handled = true;
            return;
        }
        if (e.Key == VirtualKey.Tab || _mode == Mode.Busy)
        {
            e.Handled = e.Key != VirtualKey.GamepadA && e.Key != VirtualKey.Enter || _mode == Mode.Busy;
            return;
        }
        // The Rust page takes its own directions; a direction with focus elsewhere on the page brings focus back.
        if (RustFocused || _failure.IsShown) return;
        if (SettingsInput.VerticalStep(e.Key) == 0 && SettingsInput.HorizontalStep(e.Key) == 0) return;
        e.Handled = true;
        RestoreFocus();
    }

    private void OnPreviewKeyUp(object sender, KeyRoutedEventArgs e)
    {
        if (_rustPanel is { IsOpen: true }) return;
        if (!SettingsInput.IsBack(e.Key) || ResetPrompt.IsOpen) return;
        e.Handled = true;
        if (!_backPressed) return;
        _backPressed = false;
        OnBack();
    }

    private void SetMode(Mode mode)
    {
        _mode = mode;
        ShowHint();
    }

    // The hint line as sent to the Rust page.
    private string _hint = string.Empty;

    private void ShowHint()
    {
        _hint = _error is { } error && _mode == Mode.Rest ? error : _mode switch
        {
            Mode.Grabbed => GrabbedHint,
            Mode.Options or Mode.Picker => PanelHint,
            // Loading keeps the line it had (empty on the first load, Resetting… after a reset).
            Mode.Loading => _hint,
            Mode.Busy => _busyHint,
            _ => _editor is null ? "Back when done" : RestHint,
        };
        SendRust();
    }

    /// <summary>
    /// One row card's content (render home_card): the row's name, its tag (Server or Yours), its title count and up to
    /// three thumbnails, as Rust draws them.
    /// </summary>
    private sealed class RowCard(string id)
    {
        private string _homeTitle = string.Empty;

        public string Id { get; } = id;
        public ProfileSectionRow Row { get; private set; } = new(id, string.Empty, string.Empty);

        // TVHomeCustomizeOverlay.effectiveTitle: the title Home shows for the row (its resolved section, e.g. a seasonal
        // row's in-season name), else the layout's title.
        internal string Name => _homeTitle.Length > 0 ? _homeTitle : Row.DisplayTitle;
        internal string Tag => Row.IsCustom ? "Yours" : "Server";
        internal string Count { get; private set; } = string.Empty;
        internal List<Uri> ThumbUrls { get; } = [];

        /// <summary>The spoken name: the shown title, tag, count and Hidden.</summary>
        internal string Label => string.Join(", ", new[] { Name, Tag, Count, Row.Hidden ? "Hidden" : null }
            .Where(part => !string.IsNullOrEmpty(part)));

        public void Update(ProfileSectionRow row) => Row = row;

        public void SetPreview(MediaRow preview)
        {
            _homeTitle = preview.Title.Trim();
            var count = preview.TotalCount > 0 ? preview.TotalCount : preview.Cards.Count;
            Count = count > 0 ? CountFormat.Noun(count, "title", "titles") : string.Empty;
            ThumbUrls.Clear();
            ThumbUrls.AddRange(preview.Cards.Select(card => card.BackdropUrl ?? card.ImageUrl).OfType<Uri>().Take(3));
        }
    }
}
