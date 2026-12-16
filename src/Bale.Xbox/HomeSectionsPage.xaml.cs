using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Layout;
using Bale.Core.Settings.HomeSections;
using Bale.Core.Text;
using Bale.Xbox.Controls;
using Bale.Xbox.Services;
using Bale.Xbox.Views;
using Windows.Foundation;
using Windows.System;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Automation;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Windows.UI.Xaml.Media.Imaging;
using Windows.UI.Xaml.Navigation;
using Windows.UI.Xaml.Shapes;

namespace Bale.Xbox;

/// <summary>
/// Customize Home (ui-pages.md B.2 item 8, Home sections; owner 12-08; tvOS TVHomeCustomizeOverlay.swift and
/// HomeSectionsEditorModel.swift). The layout is the profile's, saved on the Silo server (scope home), so it follows the
/// profile to every device; nothing is kept on this Xbox. One column of row cards, visible rows first, then the hidden
/// group. At rest Up/Down move focus, Select grabs a row, Right opens its options; grabbed, Up/Down move it within the
/// visible group, Select places it, Back puts it back. Back or Done saves once (ProfileHomeLayout's rule) and leaves; a
/// failed save keeps the page open with an error on the hint line. Directions, Select and Back only.
/// </summary>
public sealed partial class HomeSectionsPage : Page, IBackHandler, IRestoresFocus
{
    private enum Mode { Loading, Rest, Grabbed, Options, Picker, Busy }

    private const string RestHint = "Select to move this row · Right for row options · Back when done";
    private const string GrabbedHint = "Up or Down to move · Select to place · Back to cancel";
    private const string PanelHint = "Select to choose · Back to close";

    private static readonly HomeSectionsLayout Layout = HomeSectionsLayout.Xbox;
    private static LayoutTokens Tokens => Layout.Tokens;

    private readonly Dictionary<string, RowCard> _cards = new(StringComparer.Ordinal);
    private readonly Dictionary<string, MediaRow> _previews = new(StringComparer.Ordinal);
    private readonly StackPanel _list = new();
    private readonly ScrollViewer _scroller = new();
    private readonly TextBlock _hiddenHeading = new();
    private readonly TextBlock _message = new();
    private readonly TextBlock _hint = new();
    private readonly Button _addPill = new() { Content = "Add row" };
    private readonly Button _optionsPill = new() { Content = "Options" };
    private readonly Button _donePill = new() { Content = "Done" };
    private readonly Border _panel = new();
    private readonly Grid _panelFrame = new() { Visibility = Visibility.Collapsed };
    private readonly StackPanel _panelItems = new();
    private readonly ScrollViewer _panelScroller = new();

    private SiloClient? _client;
    private string? _profileId;
    private HomeSectionsEditor? _editor;
    private CancellationTokenSource? _work;
    private Mode _mode = Mode.Loading;
    private IReadOnlyList<ProfileSectionRow>? _beforeGrab;
    private string? _focusedId;
    private Button? _lastPill;
    private Button? _panelReturn;
    private string? _error;
    private bool _built;
    private bool _active;
    private bool _backPressed;
    private TextBlock? _titleBlock;
    private StackPanel? _pillsPanel;
    private FrameworkElement? _viewport;

    public HomeSectionsPage()
    {
        InitializeComponent();
        Loaded += (_, _) => RestoreFocus();
        ResetPrompt.Confirmed += () => _ = ResetAsync();
#if DEBUG_SERVER
        ResetPrompt.Dismissing += () =>
        {
            if (!ResetPrompt.RustShown) return;
            Control target = _rust is { IsOpen: true } && _rustHost is { } host ? host : _optionsPill;
            target.Focus(FocusState.Programmatic);
        };
#endif
        ResetPrompt.Dismissed += () => FocusPill(_optionsPill);
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        Build();
        _active = true;
        _client = Session.Client;
        _profileId = _client?.ProfileId;
#if DEBUG_SERVER
        SyncRust();
#endif
        _ = LoadAsync();
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        _active = false;
        _work?.Cancel();
#if DEBUG_SERVER
        _rustPanel?.Hide();
        CloseRust();
#endif
        base.OnNavigatedFrom(e);
    }

    private bool Owns => _active && ReferenceEquals(Frame?.Content, this) && _client is not null
        && ReferenceEquals(_client, Session.Client) && _client.ProfileId == _profileId;

    // ---------- Building ----------

    private void Build()
    {
        if (_built) return;
        _built = true;
        UseLayoutRounding = false;
        Root.Background = Brush(LayoutColors.PageBackground);

        var title = Text("Customize Home", Tokens.PageTitle, LayoutColors.TextPrimary);
        title.FontWeight = FontWeights.Bold;
        title.VerticalAlignment = VerticalAlignment.Top;
        title.HorizontalAlignment = HorizontalAlignment.Left;
        title.Margin = new Thickness(Tokens.ContentLeft, Layout.TitleTop, 0, 0);
        Root.Children.Insert(0, title);
        _titleBlock = title;

        var pills = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = Tokens.GapSmall,
            VerticalAlignment = VerticalAlignment.Top,
            HorizontalAlignment = HorizontalAlignment.Right,
            Margin = new Thickness(0, Layout.PillsTop, Tokens.Platform.Width - Tokens.ContentRight, 0),
        };
        foreach (var pill in new[] { _addPill, _optionsPill, _donePill })
        {
            LayoutV2Pill.Attach(pill, V2PillTemplateSource.Template);
            pill.GotFocus += (_, _) =>
            {
                _lastPill = pill;
                ShowHint();
            };
            pills.Children.Add(pill);
        }
        _addPill.Click += (_, _) => _ = OpenPickerAsync();
        _optionsPill.Click += (_, _) => OpenPageOptions();
        _donePill.Click += (_, _) => OnBack();
        Root.Children.Insert(1, pills);
        _pillsPanel = pills;

        _scroller.VerticalScrollBarVisibility = ScrollBarVisibility.Hidden;
        _scroller.HorizontalScrollMode = ScrollMode.Disabled;
        _scroller.IsTabStop = false;
        _list.Padding = new Thickness(Tokens.FocusReach, Tokens.GapSmall, Tokens.FocusReach, Tokens.GapSmall);
        _list.Spacing = Layout.CardGap;
        SettingsScroll.OwnBringIntoView(_list);
        _scroller.Content = _list;
        var viewport = VerticalListFadeHost.Wrap(_scroller, Layout.CardHeight + Tokens.GapSmall,
            new Thickness(Tokens.ContentLeft - Tokens.FocusReach, Layout.ListTop - Tokens.GapSmall,
                Tokens.Platform.Width - Tokens.ContentRight - Tokens.FocusReach, 0));
        viewport.VerticalAlignment = VerticalAlignment.Top;
        viewport.Height = Layout.HintTop - Layout.ListTop;
        Root.Children.Insert(2, viewport);
        _viewport = viewport;

        _hiddenHeading.FontFamily = LayoutV2.Inter;
        LayoutV2.TextLine(_hiddenHeading, Tokens.Caption);
        _hiddenHeading.Foreground = Brush(LayoutColors.TextTertiary);
        _hiddenHeading.CharacterSpacing = 60; // the render's .06em letter spacing on the group heading
        _hiddenHeading.Margin = new Thickness(Layout.HiddenHeadingInset, Tokens.GapSmall, 0, 0);

        _message.FontFamily = LayoutV2.Inter;
        LayoutV2.TextLine(_message, Tokens.Body);
        _message.Foreground = Brush(LayoutColors.TextSecondary);
        _message.VerticalAlignment = VerticalAlignment.Top;
        _message.Margin = new Thickness(Tokens.ContentLeft, Layout.ListTop, Tokens.Platform.Width - Tokens.ContentRight, 0);
        Root.Children.Insert(3, _message);

        _hint.FontFamily = LayoutV2.Inter;
        LayoutV2.TextLine(_hint, Tokens.Caption);
        _hint.VerticalAlignment = VerticalAlignment.Top;
        _hint.Margin = new Thickness(Tokens.ContentLeft, Layout.HintTop, Tokens.Platform.Width - Tokens.ContentRight, 0);
        Root.Children.Insert(4, _hint);
        AccentGradient.Attach(Root);

        // Row options and the Add row list: a panel on the page's overlay layer, at the row's (or pill's) right end.
        _panel.Width = Layout.OptionsWidth;
        _panel.Padding = new Thickness(Layout.OptionsPadding);
        _panel.CornerRadius = new CornerRadius(Layout.OptionsRadius);
        _panel.Background = Brush(LayoutColors.PanelSurface);
        _panelItems.Spacing = 0;
        _panelItems.Padding = new Thickness(Tokens.FocusReach, Tokens.GapSmall, Tokens.FocusReach, Tokens.GapSmall);
        _panelScroller.Content = _panelItems;
        _panelScroller.VerticalScrollBarVisibility = ScrollBarVisibility.Hidden;
        _panelScroller.IsTabStop = false;
        SettingsScroll.OwnBringIntoView(_panelItems);
        _panel.Child = VerticalListFadeHost.Wrap(_panelScroller, Tokens.ButtonHeight + Tokens.GapSmall,
            new Thickness(-Tokens.FocusReach, -Tokens.GapSmall, -Tokens.FocusReach, -Tokens.GapSmall));
        // Floating surfaces cast their shadow from a separate host with a Shape mask of the same size and corners
        // (UiShadow accepts only Shape or TextBlock masks), as CalendarPage's picker and OverlayMenuPanel do.
        var (shadowHost, shadowMask) = ShadowHost(Layout.OptionsRadius);
        _panelFrame.Children.Add(shadowHost);
        _panelFrame.Children.Add(_panel);
        Overlay.Children.Add(_panelFrame);
        SurfaceShadow.Attach(shadowHost, shadowMask, LayoutV2.FloatingSurfaceShadow);
        ShowHint();
    }

    // ---------- Loading ----------

    private async Task LoadAsync()
    {
        if (_client is not { } client) return;
        _work?.Cancel();
        using var work = new CancellationTokenSource();
        _work = work;
        SetMode(Mode.Loading);
        _message.Text = "Loading Home rows…";
        _message.Visibility = Visibility.Visible;
        if (HomeRowsSnapshot.TryGet(client, out var shown)) Preview(shown);
        else _ = PreviewAsync(client, work.Token);
        try
        {
            var read = await client.HomeSections.LoadAsync(work.Token);
            if (!Owns || work.IsCancellationRequested) return;
            _editor = new HomeSectionsEditor(read.Rows, read.Saved);
            _error = null;
            _message.Visibility = Visibility.Collapsed;
            SetMode(Mode.Rest);
            Rebuild();
            FocusFirstRow();
        }
        catch (OperationCanceledException) when (work.IsCancellationRequested) { }
        catch (Exception error)
        {
            if (!Owns || work.IsCancellationRequested) return;
            Log.Error("Home sections load", error);
            _message.Text = "Couldn’t load your Home rows. Try again when the server is reachable.";
            _message.Visibility = Visibility.Visible;
            SetMode(Mode.Rest);
            FocusPill(_donePill);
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
#if DEBUG_SERVER
        SendRust();
#endif
    }

    // ---------- Rows ----------

    private void Rebuild()
    {
        if (_editor is not { } editor) return;
        var display = editor.DisplayRows;
        var visible = editor.VisibleRows.Count;
        var ids = display.Select(row => row.Id).ToHashSet(StringComparer.Ordinal);
        foreach (var gone in _cards.Keys.Where(id => !ids.Contains(id)).ToList()) _cards.Remove(gone);

        _list.Children.Clear();
        for (var index = 0; index < display.Count; index++)
        {
            var row = display[index];
            if (index == visible)
            {
                _hiddenHeading.Text = $"HIDDEN ({display.Count - visible})";
                _list.Children.Add(_hiddenHeading);
            }
            if (!_cards.TryGetValue(row.Id, out var card))
            {
                card = new RowCard(this, row.Id);
                _cards[row.Id] = card;
                if (_previews.TryGetValue(row.Id, out var preview)) card.SetPreview(preview);
            }
            card.Update(row);
            _list.Children.Add(card.Button);
        }
        if (display.Count == 0)
        {
            _message.Text = "No rows on this page yet. Select Add row to add your first row.";
            _message.Visibility = Visibility.Visible;
        }
        else if (_mode != Mode.Loading && _message.Visibility == Visibility.Visible && _editor is not null) _message.Visibility = Visibility.Collapsed;
        PaintAll();
#if DEBUG_SERVER
        SendRust();
#endif
    }

    private void PaintAll()
    {
        foreach (var card in _cards.Values) card.Paint(_mode == Mode.Grabbed && card.Id == _focusedId);
    }

    private List<RowCard> OrderedCards() => _editor?.DisplayRows.Select(row => _cards[row.Id]).ToList() ?? [];

    private void FocusFirstRow()
    {
        if (OrderedCards().FirstOrDefault() is { } first) FocusCard(first.Id);
        else FocusPill(_addPill);
    }

    private void FocusCard(string id)
    {
        if (!_cards.TryGetValue(id, out var card)) return;
        _focusedId = id;
#if DEBUG_SERVER
        if (FocusRustCard(card)) return;
#endif
        FocusRetry.Until(this, () => !Owns || card.Button.Focus(FocusState.Keyboard) && card.Button.FocusState != FocusState.Unfocused);
    }

    private void FocusPill(Button pill)
    {
        _lastPill = pill;
#if DEBUG_SERVER
        if (FocusRustPill(pill)) return;
#endif
        FocusRetry.Until(this, () => !Owns || pill.Focus(FocusState.Keyboard) && pill.FocusState != FocusState.Unfocused);
    }

    private void OnCardFocused(RowCard card)
    {
        _focusedId = card.Id;
        card.Paint(_mode == Mode.Grabbed);
        FocusRetry.Until(this, () => !Owns || card.Button.FocusState == FocusState.Unfocused
            || SettingsScroll.Reveal(_scroller, _list, card.Button, animate: false, pivot: false));
        ShowHint();
    }

    private void OnCardSelected(RowCard card)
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
            OpenRowOptions(card);
            return;
        }
        _beforeGrab = _editor.Rows;
        SetMode(Mode.Grabbed);
        PaintAll();
    }

    private void Place()
    {
        _beforeGrab = null;
        SetMode(Mode.Rest);
        PaintAll();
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

    private void OpenRowOptions(RowCard card, double? rowTop = null)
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
        ShowPanel(card.Button, items, Mode.Options, rowTop: rowTop);
    }

    private void OpenPageOptions()
    {
        if (_mode != Mode.Rest || _client is null) return;
        ShowPanel(_optionsPill, new PanelEntry[] { new("Reset to server default", () =>
        {
            ClosePanel(focusReturn: false);
            // TVHomeCustomizeOverlay: the reset confirms first (home.customize.resetConfirm*).
            ResetPrompt.Show("Reset to Server Default?",
                "This restores the server’s default rows and order for your profile.", "Reset Layout");
#if DEBUG_SERVER
            SendRust();
#endif
        }, Destructive: true) }, Mode.Options);
    }

    private async Task OpenPickerAsync()
    {
        if (_mode != Mode.Rest || _editor is null || _client is not { } client) return;
        SetMode(Mode.Busy);
        _hint.Text = "Loading rows you can add…";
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
        ShowPanel(_addPill, items, Mode.Picker, wide: true);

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

    private void ShowPanel(FrameworkElement anchor, IReadOnlyList<PanelEntry> items, Mode mode,
        bool wide = false, double? rowTop = null)
    {
#if DEBUG_SERVER
        if (ShowRustPanel(anchor, items, mode, wide, rowTop)) return;
#endif
        _panelItems.Children.Clear();
        foreach (var item in items)
            _panelItems.Children.Add(item.Heading ? PanelHeading(item.Label)
                : PanelItem(item.Label, item.Destructive, item.Detail, item.Act));
        if (_panelItems.Children.OfType<Button>().FirstOrDefault() is not { } first) return;
        _panelReturn = anchor as Button;
        // Row options sit at the row's right end; the Add row list is the list's width, from the first art line.
        var width = wide ? Tokens.ContentWidth : Layout.OptionsWidth;
        var top = wide ? Layout.ListTop : anchor.TransformToVisual(Root).TransformPoint(new Point()).Y;
        if (!wide && ReferenceEquals(anchor, _optionsPill)) top = Layout.ListTop;
        _panel.Width = width;
        _panel.MaxHeight = Layout.ListBottom - top;
        _panelScroller.MaxHeight = _panel.MaxHeight - 2 * Layout.OptionsPadding + 2 * Tokens.GapSmall;
        Canvas.SetLeft(_panelFrame, Tokens.ContentRight - width);
        Canvas.SetTop(_panelFrame, top);
        _panelFrame.Visibility = Visibility.Visible;
        _panelFrame.UpdateLayout();
        // A panel that would cross the list's bottom moves up to end on it.
        var overflow = top + _panel.ActualHeight - Layout.ListBottom;
        if (overflow > 0) Canvas.SetTop(_panelFrame, Math.Max(Layout.ListTop, top - overflow));
        SetMode(mode);
        _panelScroller.ChangeView(null, 0, null, disableAnimation: true);
        FocusRetry.Until(this, () => !Owns || first.Focus(FocusState.Keyboard) && first.FocusState != FocusState.Unfocused);
    }

    private void ClosePanel(bool focusReturn = true)
    {
#if DEBUG_SERVER
        if (_rustPanel is { IsOpen: true } panel)
            panel.Hide(_rustHost);
#endif
        _panelFrame.Visibility = Visibility.Collapsed;
        _panelItems.Children.Clear();
        SetMode(Mode.Rest);
        if (!focusReturn) return;
        if (_panelReturn is { } pill && (ReferenceEquals(pill, _addPill) || ReferenceEquals(pill, _optionsPill))) FocusPill(pill);
        else if (_focusedId is { } id && _cards.ContainsKey(id)) FocusCard(id);
        else FocusFirstRow();
    }

    private TextBlock PanelHeading(string text)
    {
        var heading = Text(text.ToUpperInvariant(), Tokens.Caption, LayoutColors.TextTertiary);
        heading.Margin = new Thickness(Tokens.GapMedium, Tokens.GapSmall, 0, Tokens.GapSmall);
        return heading;
    }

    private Button PanelItem(string label, bool destructive, string? detail, Action? act)
    {
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition());
        var name = Text(label, Tokens.Body, destructive ? LayoutColors.DestructiveOnDark : LayoutColors.TextPrimary);
        name.VerticalAlignment = VerticalAlignment.Center;
        grid.Children.Add(name);
        TextBlock? value = null;
        if (!string.IsNullOrEmpty(detail))
        {
            value = Text(detail, Tokens.Body, LayoutColors.TextQuaternary);
            value.VerticalAlignment = VerticalAlignment.Center;
            value.HorizontalAlignment = HorizontalAlignment.Right;
            value.Margin = new Thickness(Tokens.GapMedium, 0, 0, 0);
            Grid.SetColumn(value, 1);
            grid.Children.Add(value);
        }
        var button = new Button { Height = Tokens.ButtonHeight, HorizontalAlignment = HorizontalAlignment.Stretch, FontFamily = LayoutV2.Inter };
        var surface = LayoutV2.Button(button, V2ButtonTemplateSource.Template, grid, Tokens.ButtonRadius, null,
            new Thickness(8 * Tokens.Unit, 0, 8 * Tokens.Unit, 0));
        AutomationProperties.SetName(button, detail is null ? label : label + ", " + detail);
        void Paint()
        {
            var focused = button.FocusState != FocusState.Unfocused;
            surface.Background = focused ? Brush(LayoutColors.FocusedFill) : null;
            name.FontWeight = focused ? FontWeights.SemiBold : FontWeights.Normal;
            name.Foreground = Brush(destructive ? focused ? LayoutColors.DestructiveOnLight : LayoutColors.DestructiveOnDark
                : focused ? LayoutColors.FocusedText : LayoutColors.TextPrimary);
            if (value is not null) value.Foreground = Brush(focused ? LayoutColors.FocusedText : LayoutColors.TextQuaternary);
        }
        button.GotFocus += (_, _) =>
        {
            Paint();
            FocusRetry.Until(this, () => !Owns || button.FocusState == FocusState.Unfocused
                || SettingsScroll.Reveal(_panelScroller, _panelItems, button, animate: false, pivot: false));
        };
        button.LostFocus += (_, _) => Paint();
        button.Click += (_, _) =>
        {
            if (Owns && act is not null) act();
        };
        Paint();
        return button;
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
        else FocusPill(_addPill);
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
        SetMode(Mode.Busy);
        _hint.Text = "Saving…";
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
            else FocusPill(_donePill);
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
        _hint.Text = "Resetting…";
        SetMode(Mode.Busy);
        try
        {
            await client.HomeSections.ResetAsync();
            if (!Owns) return;
            _editor = null;
            _cards.Clear();
            _list.Children.Clear();
            await LoadAsync();
        }
        catch (Exception error)
        {
            Log.Error("Home sections reset", error);
            if (!Owns) return;
            _error = "Couldn’t reset your Home rows. Check the connection and try again.";
            SetMode(Mode.Rest);
            FocusPill(_optionsPill);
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
        if (_focusedId is { } id && _cards.ContainsKey(id)) FocusCard(id);
        else if (_editor is not null) FocusFirstRow();
        else FocusPill(_lastPill ?? _donePill);
    }

    private void OnPreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (!Owns || ResetPrompt.IsOpen) return;
#if DEBUG_SERVER
        if (_rustPanel is { IsOpen: true })
        {
            e.Handled = e.Key == VirtualKey.Tab;
            return;
        }
#endif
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
#if DEBUG_SERVER
        // The Rust page takes its own directions; the panels and the prompt are XAML.
        if (RustFocused) return;
#endif
        var vertical = SettingsInput.VerticalStep(e.Key);
        var horizontal = SettingsInput.HorizontalStep(e.Key);
        if (vertical == 0 && horizontal == 0) return;
        e.Handled = true;
        var focused = FocusManager.GetFocusedElement() as DependencyObject;

        switch (_mode)
        {
            case Mode.Grabbed:
                if (vertical != 0) MoveGrabbed(vertical);
                return;
            case Mode.Options or Mode.Picker:
                if (horizontal < 0 && _mode == Mode.Options) ClosePanel();
                else if (vertical != 0) Step(_panelItems.Children.OfType<Button>().ToList(), focused, vertical);
                return;
        }

        var pills = new List<Button> { _addPill, _optionsPill, _donePill };
        if (focused is Button pill && pills.Contains(pill))
        {
            if (horizontal != 0)
            {
                var next = pills[Math.Clamp(pills.IndexOf(pill) + horizontal, 0, pills.Count - 1)];
                if (!ReferenceEquals(next, pill)) FocusPill(next);
            }
            else if (vertical < 0) BackBar.FocusFrom(pill);
            else if (_focusedId is { } id && _cards.ContainsKey(id)) FocusCard(id);
            else FocusFirstRow();
            return;
        }

        var cards = OrderedCards();
        var index = cards.FindIndex(card => SettingsInput.IsWithin(focused, card.Button));
        if (index < 0)
        {
            RestoreFocus();
            return;
        }
        if (horizontal > 0) OpenRowOptions(cards[index]);
        else if (vertical < 0 && index == 0) FocusPill(_lastPill ?? _donePill);
        else if (vertical != 0 && index + vertical < cards.Count) FocusCard(cards[index + vertical].Id);
        // Left and Down at the last row stay put (no sideways fallback).
    }

    private void Step(List<Button> buttons, DependencyObject? focused, int step)
    {
        var index = buttons.FindIndex(button => SettingsInput.IsWithin(focused, button));
        var target = Math.Clamp(index + step, 0, buttons.Count - 1);
        if (index >= 0 && target != index)
            FocusRetry.Until(this, () => !Owns || buttons[target].Focus(FocusState.Keyboard));
    }

    private void OnPreviewKeyUp(object sender, KeyRoutedEventArgs e)
    {
#if DEBUG_SERVER
        if (_rustPanel is { IsOpen: true }) return;
#endif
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

    private void ShowHint()
    {
        if (_error is { } error && _mode == Mode.Rest)
        {
            _hint.Text = error;
            _hint.Foreground = Brush(LayoutColors.DestructiveOnDark);
            return;
        }
        _hint.Foreground = Brush(LayoutColors.TextSecondary);
        _hint.Text = _mode switch
        {
            Mode.Grabbed => GrabbedHint,
            Mode.Options or Mode.Picker => PanelHint,
            Mode.Loading or Mode.Busy => _hint.Text,
            _ => _editor is null ? "Back when done" : RestHint,
        };
#if DEBUG_SERVER
        SendRust();
#endif
    }

    // ---------- Helpers ----------

    private static TextBlock Text(string text, LayoutText font, uint color)
    {
        var block = new TextBlock { Text = text, FontFamily = LayoutV2.Inter, Foreground = Brush(color) };
        LayoutV2.TextLine(block, font);
        return block;
    }

    private static (Grid Host, Rectangle Mask) ShadowHost(double radius)
    {
        var mask = new Rectangle { Fill = LayoutV2.White, RadiusX = radius, RadiusY = radius };
        var host = new Grid { IsHitTestVisible = false };
        host.Children.Add(mask);
        return (host, mask);
    }

    private static SolidColorBrush Brush(uint argb, double opacity = 1) => new(LayoutV2.FromArgb(argb)) { Opacity = opacity };

    /// <summary>
    /// One row card (render home_card): handle (grip, eye-off when hidden, up/down while grabbed), the row's name over its
    /// tag (Server or Yours) and title count, three wide thumbnails and an eye (eye-off when hidden). White when
    /// focused; a hidden row is dimmed unless focused; a grabbed row lifts with the floating-surface shadow.
    /// </summary>
    private sealed class RowCard
    {
        private readonly Border _surface;
        private readonly Viewbox _grip = LucideIcon.Create(LucidePaths.GripVertical, Layout.IconSize);
        private readonly Viewbox _handleHidden = LucideIcon.Create(LucidePaths.EyeOff, Layout.IconSize);
        private readonly Viewbox _grabbed = LucideIcon.Create(LucidePaths.ChevronsUpDown, Layout.IconSize);
        private readonly Viewbox _eye = LucideIcon.Create(LucidePaths.Eye, Layout.IconSize);
        private readonly Viewbox _eyeOff = LucideIcon.Create(LucidePaths.EyeOff, Layout.IconSize);
        private readonly TextBlock _name = Text(string.Empty, Tokens.Body, LayoutColors.TextPrimary);
        private readonly TextBlock _badge = Text(string.Empty, Tokens.Caption, LayoutColors.TextQuaternary);
        private readonly Border _badgeBox = new();
        private readonly TextBlock _count = Text(string.Empty, Tokens.Caption, LayoutColors.TextQuaternary);
        private readonly Border[] _thumbs = new Border[3];
        private readonly Grid _shadowHost;
        private string _homeTitle = string.Empty;

        /// <summary>The name, count and thumbnails as drawn, for the Rust page.</summary>
        internal string Name => _name.Text;
        internal string Tag => _badge.Text;
        internal string Count => _count.Text;
        internal List<Uri> ThumbUrls { get; } = [];

        // TVHomeCustomizeOverlay.effectiveTitle: the title Home shows for the row (its resolved section, e.g. a seasonal
        // row's in-season name), else the layout's title.
        private string Title => _homeTitle.Length > 0 ? _homeTitle : Row.DisplayTitle;

        public RowCard(HomeSectionsPage page, string id)
        {
            Id = id;
            Button = new Button { Height = Layout.CardHeight, HorizontalAlignment = HorizontalAlignment.Stretch, FontFamily = LayoutV2.Inter };
            var grid = new Grid { ColumnSpacing = Tokens.GapMedium };
            foreach (var width in new[] { GridLength.Auto, new GridLength(1, GridUnitType.Star), GridLength.Auto, GridLength.Auto })
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = width });

            // One Path per icon, toggled by visibility (AGENTS.md: icons switch by state this way).
            var handle = new Grid { Width = Layout.IconSize, Height = Layout.IconSize, VerticalAlignment = VerticalAlignment.Center };
            handle.Children.Add(_grip);
            handle.Children.Add(_handleHidden);
            handle.Children.Add(_grabbed);
            grid.Children.Add(handle);

            var caption = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            _name.TextTrimming = TextTrimming.CharacterEllipsis;
            caption.Children.Add(_name);
            var meta = new StackPanel { Orientation = Orientation.Horizontal, Spacing = Tokens.GapSmall };
            _badgeBox.Padding = new Thickness(Layout.BadgePadding, 0, Layout.BadgePadding, 0);
            _badgeBox.CornerRadius = new CornerRadius(Layout.BadgeRadius);
            _badgeBox.BorderThickness = new Thickness(Tokens.FocusLine / 2);
            _badgeBox.VerticalAlignment = VerticalAlignment.Center;
            _badgeBox.Child = _badge;
            meta.Children.Add(_badgeBox);
            meta.Children.Add(_count);
            caption.Children.Add(meta);
            Grid.SetColumn(caption, 1);
            grid.Children.Add(caption);

            var thumbs = new StackPanel { Orientation = Orientation.Horizontal, Spacing = Tokens.GapSmall, VerticalAlignment = VerticalAlignment.Center };
            for (var index = 0; index < _thumbs.Length; index++)
            {
                _thumbs[index] = new Border
                {
                    Width = Layout.ThumbWidth,
                    Height = Layout.ThumbHeight,
                    CornerRadius = new CornerRadius(Layout.ThumbRadius),
                    Background = Brush(LayoutColors.FillOnDark, LayoutColors.RestFillOpacity),
                };
                thumbs.Children.Add(_thumbs[index]);
            }
            Grid.SetColumn(thumbs, 2);
            grid.Children.Add(thumbs);

            var eye = new Grid { Width = Layout.IconSize, Height = Layout.IconSize, VerticalAlignment = VerticalAlignment.Center };
            eye.Children.Add(_eye);
            eye.Children.Add(_eyeOff);
            Grid.SetColumn(eye, 3);
            grid.Children.Add(eye);

            _surface = LayoutV2.Button(Button, page.V2ButtonTemplateSource.Template, grid, Layout.CardRadius, null,
                new Thickness(Layout.CardPadding, 0, Layout.CardPadding, 0));
            // The grabbed lift's shadow: a host behind the surface, shown only while the row is grabbed.
            var (shadowHost, shadowMask) = ShadowHost(Layout.CardRadius);
            _shadowHost = shadowHost;
            _shadowHost.Visibility = Visibility.Collapsed;
            if (_surface.Parent is Panel layout) layout.Children.Insert(0, _shadowHost);
            SurfaceShadow.Attach(_shadowHost, shadowMask, LayoutV2.FloatingSurfaceShadow);
            Button.GotFocus += (_, _) => page.OnCardFocused(this);
            Button.LostFocus += (_, _) => Paint(false);
            Button.Click += (_, _) => page.OnCardSelected(this);
            Row = new ProfileSectionRow(id, string.Empty, string.Empty);
        }

        public string Id { get; }
        public Button Button { get; }
        public ProfileSectionRow Row { get; private set; }

        public void Update(ProfileSectionRow row)
        {
            Row = row;
            _name.Text = Title;
            _badge.Text = row.IsCustom ? "Yours" : "Server";
            NameButton();
        }

        /// <summary>The spoken name: the shown title, tag, count and Hidden, as drawn now.</summary>
        internal string Label => string.Join(", ", new[] { _name.Text, _badge.Text, _count.Text,
            Row.Hidden ? "Hidden" : null }.Where(part => !string.IsNullOrEmpty(part)));

        private void NameButton() => AutomationProperties.SetName(Button, Label);

        public void SetPreview(MediaRow preview)
        {
            _homeTitle = preview.Title.Trim();
            _name.Text = Title;
            var count = preview.TotalCount > 0 ? preview.TotalCount : preview.Cards.Count;
            _count.Text = count > 0 ? CountFormat.Noun(count, "title", "titles") : string.Empty;
            NameButton();
            var cards = preview.Cards.Where(card => (card.BackdropUrl ?? card.ImageUrl) is not null).Take(_thumbs.Length).ToList();
            ThumbUrls.Clear();
            ThumbUrls.AddRange(cards.Select(card => (card.BackdropUrl ?? card.ImageUrl)!));
            for (var index = 0; index < _thumbs.Length; index++)
            {
                _thumbs[index].Child = index < cards.Count ? new Image
                {
                    Stretch = Stretch.UniformToFill,
                    Source = new BitmapImage(cards[index].BackdropUrl ?? cards[index].ImageUrl)
                    {
                        // Thumbnails are drawn at 1080p device pixels, twice the layout units.
                        DecodePixelWidth = (int)Math.Ceiling(Layout.ThumbWidth * 2),
                        DecodePixelType = DecodePixelType.Physical,
                    },
                } : null;
            }
        }

        public void Paint(bool grabbed)
        {
            var focused = Button.FocusState != FocusState.Unfocused;
            var ink = focused ? LayoutColors.FocusedText : LayoutColors.TextPrimary;
            var sub = focused ? LayoutColors.FocusedText : LayoutColors.TextQuaternary;
            _surface.Background = focused ? Brush(LayoutColors.FocusedFill) : Brush(LayoutColors.FillOnDark, LayoutColors.RestFillOpacity);
            Button.Opacity = Row.Hidden && !focused ? Layout.HiddenOpacity : 1;
            _name.Foreground = Brush(ink);
            _name.FontWeight = focused ? FontWeights.SemiBold : FontWeights.Medium;
            _badge.Foreground = _count.Foreground = Brush(sub);
            _badgeBox.BorderBrush = Brush(sub);
            _grip.Visibility = !grabbed && !Row.Hidden ? Visibility.Visible : Visibility.Collapsed;
            _handleHidden.Visibility = !grabbed && Row.Hidden ? Visibility.Visible : Visibility.Collapsed;
            _grabbed.Visibility = grabbed ? Visibility.Visible : Visibility.Collapsed;
            _eye.Visibility = Row.Hidden ? Visibility.Collapsed : Visibility.Visible;
            _eyeOff.Visibility = Row.Hidden ? Visibility.Visible : Visibility.Collapsed;
            foreach (var icon in new[] { _grip, _handleHidden, _grabbed, _eye, _eyeOff })
                if (icon.Child is Windows.UI.Xaml.Shapes.Path path) path.Stroke = Brush(sub);
            _shadowHost.Visibility = grabbed ? Visibility.Visible : Visibility.Collapsed;
        }
    }
}
