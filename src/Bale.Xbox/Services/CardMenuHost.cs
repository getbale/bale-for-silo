using Bale.Core;
using Bale.Core.Browse;
using Bale.Core.Detail;
using Bale.Xbox.Controls;
using Bale.Xbox.Views;
using Windows.System;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;

namespace Bale.Xbox.Services;

/// <summary>Shared Menu/Application/hold-Select input, modal focus, optimistic writes and rollback for TV cards.</summary>
internal sealed class CardMenuHost
{
    // Android's TvMediaCard/TvDetailEpisodeCard use the platform long-press (DPAD-center hold).
    private readonly DispatcherTimer _hold = new() { Interval = TimeSpan.FromMilliseconds(500) };
    private readonly Page _page;
    private readonly Control _surface;
    private readonly Action<object> _activate;
    private readonly Func<CardView, MediaRow?>? _homeRow;
    private readonly Func<SkylineModalDialog?>? _landingReader;
    private readonly Action<object>? _restoreGridCard;
    private readonly CardActionMenu _menu = new();
    private readonly HashSet<string> _pending = new(StringComparer.Ordinal);
    private static CardMenuHost? _active;
    private ContentControl? _pressed;
    private object? _pressedItem;
    private VirtualKey? _heldKey;
    private bool _longPress;
    private bool _loaded;
    private bool _surfaceHitTestVisible;
    private bool _surfaceBlocked;
    private int _generation;
    private CancellationTokenSource? _opening;
    private ContentControl? _origin;
    private SkylineModalDialog? _reader;
    private OverlayMenuPanel? _shellPanel;
    private Target? _target;
    private SiloClient? _client;
    private string? _profile;

    private sealed record Target(string ContentId, object Item, ItemFlags Flags, IReadOnlyList<CardMenuEntry> Entries,
        Action<ItemFlags, CardAction> Apply, Action Restore, MediaCard? HomeCard = null);

    public CardMenuHost(Page page, Control surface, Action<object> activate, Func<CardView, MediaRow?>? homeRow = null,
        Func<SkylineModalDialog?>? landingReader = null, Action<object>? restoreGridCard = null)
    {
        _page = page;
        _surface = surface;
        _activate = activate;
        _homeRow = homeRow;
        _landingReader = landingReader;
        _restoreGridCard = restoreGridCard;
        // All card pages have a full-page Grid. Appending the shared control leaves rail XAML/geometry alone.
        ((Grid)page.Content).Children.Add(_menu);
        page.PreviewKeyDown += OnKeyDown;
        page.PreviewKeyUp += OnKeyUp;
        surface.GettingFocus += OnSurfaceGettingFocus;
        page.Loaded += (_, _) => _loaded = true;
        page.Unloaded += (_, _) =>
        {
            _loaded = false;
            CancelPress();
            Close(restore: false);
            _menu.ClearStatus();
        };
        page.LostFocus += (_, _) =>
        {
            if (!_longPress && _pressed is not null && !ReferenceEquals(FocusedCard(), _pressed))
            {
                _hold.Stop();
                _pressed = null;
                _pressedItem = null;
            }
        };
        _hold.Tick += (_, _) =>
        {
            _hold.Stop();
            if (_pressed is { } origin && ReferenceEquals(origin.Content, _pressedItem))
            {
                _longPress = true;
                _ = OpenAsync(origin);
            }
        };
        _menu.Dismissed += () => Close();
        _menu.Chosen += OnChosen;
    }

    internal bool IsEnabled { get; set; } = true;

#if DEBUG_SERVER
    private bool UseRustPanel() => _page switch
    {
        CalendarPage => DebugRustCalendar.Enabled,
        CatalogGridPage => DebugRustGrid.Enabled,
        SearchPage => DebugRustSearch.Enabled,
        PersonPage => DebugRustPerson.Enabled,
        DetailPage => DebugRustDetail.Enabled,
        BrowsePage => DebugRustLanding.Enabled,
        _ => false,
    };
#endif

    public event Action<object>? Changed;
    public event Action<MediaCard>? DismissedFromHome;
    /// <summary>Continue Watching's Play/Resume card action, with the card item; its owner starts the playback.</summary>
    public event Action<object>? PlayRequested;
    public bool IsOpen => _menu.IsOpen || _opening is not null || _reader is not null;

    /// <summary>System Back must dismiss a card popup before the page/shell handles its own Back chain.</summary>
    public static bool CloseActive() => _active?.Close() == true;

    internal XamlFocusRouter.Binding? RouterOverlay() => _reader?.RouterActions() ?? (IsOpen
        ? _menu.RouterZone()
        : null);

    internal object? RouterOpener => _target?.Item;
    internal void CloseForRouter() => Close(restore: false);

    private void OnKeyDown(object sender, KeyRoutedEventArgs args)
    {
        try
        {
            if (args.Handled || !IsEnabled) return;
            // TvMediaCardActions.kt swallows the rest of the opening hold, including repeat downs and key-up.
            if (_heldKey == args.Key)
            {
                args.Handled = true;
                return;
            }

            if (IsOpen)
            {
                if (args.Key is VirtualKey.Escape or VirtualKey.Back or VirtualKey.GamepadB or VirtualKey.GamepadMenu or VirtualKey.Application)
                {
                    args.Handled = true;
                    if (!args.KeyStatus.WasKeyDown) Close();
                }
                else if (_menu.IsOpen)
                {
                    _menu.HandleNavigation(args);
                }
                else if (IsDirection(args.Key))
                {
                    // Don't open an asynchronously loaded membership menu after its owner moved on.
                    Close();
                }

                return;
            }

            if (FocusedCard() is not { } origin) return;
            if (args.Key is VirtualKey.GamepadMenu or VirtualKey.Application)
            {
                args.Handled = true;
                if (!args.KeyStatus.WasKeyDown) _ = OpenAsync(origin);
            }
            else if (args.Key is VirtualKey.GamepadA or VirtualKey.Enter or VirtualKey.Space)
            {
                // Delay the ordinary click until release, so a hold cannot also open/play the card.
                args.Handled = true;
                if (args.KeyStatus.WasKeyDown || _heldKey is not null) return;
                _pressed = origin;
                _pressedItem = origin.Content;
                _heldKey = args.Key;
                _longPress = false;
                _hold.Start();
            }
        }
        catch (Exception ex)
        {
            args.Handled = true;
            Log.Error("Card menu input", ex);
        }
    }

    private void OnKeyUp(object sender, KeyRoutedEventArgs args)
    {
        try
        {
            if (_heldKey != args.Key) return;
            args.Handled = true;
            var item = !_longPress && _pressed is { } origin && ReferenceEquals(origin.Content, _pressedItem)
                && ReferenceEquals(origin, FocusedCard()) ? _pressedItem : null;
            CancelPress();
            if (item is not null) _activate(item);
        }
        catch (Exception ex)
        {
            Log.Error("Card activation", ex);
        }
    }

    private void OnSurfaceGettingFocus(UIElement sender, GettingFocusEventArgs args)
    {
        try
        {
            // Keep programmatic/page-refresh focus moves inside the popup too, without disabling cards.
            if (_menu.IsOpen && _menu.FocusTarget is { } row) args.TrySetNewFocusedElement(row);
        }
        catch (Exception ex)
        {
            Log.Error("Card menu focus capture", ex);
        }
    }

    private async Task OpenAsync(ContentControl origin)
    {
        if (!_loaded || IsOpen || Session.Client is not { } client || origin.Content is not { } item) return;
        var id = item switch
        {
            // TvCollectionRow.kt: collection cards have no card menu; TvItemCollectionsRow.kt gives its titles none either.
            CardView { Card.IsCollection: true } or CardView { HasCardMenu: false } => string.Empty,
            CardView card => card.Card.ContentId,
            EpisodeView episode => episode.Episode.ContentId,
            _ => string.Empty,
        };
        if (id.Length == 0 || _pending.Contains(id)) return;
        _active?.Close();
        _active = this;
        var generation = ++_generation;
        var profile = client.ProfileId;
        using var opening = new CancellationTokenSource();
        _opening = opening;
        try
        {
            var target = await CreateTargetAsync(client, item, opening.Token);
            if (generation != _generation || !_loaded || !ReferenceEquals(client, Session.Client) || client.ProfileId != profile
                || !ReferenceEquals(origin.Content, item)) return;
            _target = target;
            _origin = origin;
            _client = client;
            _profile = profile;
            // A focusable Android Popup leaves its card enabled and visually focused. Block input
            // without UWP's disabled-content dimming, then suppress the card's ordinary blur styling.
            CardFocus.ApplyRingOnly(origin, focused: false);
            _surfaceHitTestVisible = _surface.IsHitTestVisible;
            _surfaceBlocked = true;
            _surface.IsHitTestVisible = false;
            // A landing page sits under the shell bar. Put its v2 scrim and panel above both while
            // continuing to route hold-Select release and Menu/Back through this card host.
            _shellPanel = ShellPage.Current?.GetCardMenuOverlay(_page);
            if (_shellPanel is { } shellPanel)
            {
                shellPanel.PreviewKeyDown += OnKeyDown;
                shellPanel.PreviewKeyUp += OnKeyUp;
            }
#if DEBUG_SERVER
            _menu.Show(target.Entries, origin, _shellPanel, useRust: UseRustPanel());
#else
            _menu.Show(target.Entries, origin, _shellPanel);
#endif
        }
        catch (OperationCanceledException) when (opening.IsCancellationRequested)
        {
        }
        catch (Exception ex)
        {
            Log.Error("Card menu load", ex);
            if (generation == _generation && _loaded)
            {
                Close();
                _menu.ShowStatus("Couldn't load card actions. Try again.");
            }
        }
        finally
        {
            if (ReferenceEquals(_opening, opening))
            {
                _opening = null;
                if (!_menu.IsOpen && ReferenceEquals(_active, this)) _active = null;
            }
        }
    }

    private async Task<Target> CreateTargetAsync(SiloClient client, object item, CancellationToken cancellationToken)
    {
        switch (item)
        {
            case CardView view:
            {
                var before = view.Card;
                var row = _homeRow?.Invoke(view);
                var flags = view.Kind == MediaCardKind.CalendarWide
                    ? (await client.Detail.GetAsync(before.ContentId).WaitAsync(cancellationToken)).Flags with { Played = before.Flags.Played }
                    : before.Flags;
                var entries = view.Kind == MediaCardKind.CalendarWide ? CardMenu.ForFlags(flags)
                    : CardMenu.ForCard(before, row is not null, row?.SectionType ?? string.Empty,
                        landing: _landingReader?.Invoke() is not null);
                return new(before.ContentId, item, flags, entries,
                    (updated, action) =>
                    {
                        view.UpdateCard((action == CardAction.Watched ? before.WithPlayed(updated.Played) : before) with { Flags = updated });
                        Changed?.Invoke(view);
                    },
                    () => { view.UpdateCard(before); Changed?.Invoke(view); }, row is not null ? before : null);
            }
            case EpisodeView view:
            {
                var before = view.Episode;
                var favorite = await client.Detail.IsFavoriteAsync(before.ContentId, cancellationToken);
                return new(before.ContentId, item, new(false, favorite, before.Played), CardMenu.ForEpisode(before.Played, favorite),
                    (flags, action) =>
                    {
                        if (action == CardAction.Watched) view.Update(before.WithPlayed(flags.Played));
                        Changed?.Invoke(view);
                    },
                    () => { view.Update(before); Changed?.Invoke(view); });
            }
            default:
                throw new ArgumentException("Not a media card.", nameof(item));
        }
    }

    private async void OnChosen(CardAction action)
    {
        if (_target is not { } target || _client is not { } client || !ReferenceEquals(client, Session.Client) || client.ProfileId != _profile) return;
        if (action == CardAction.Details)
        {
            if (target.Item is CardView view && _landingReader?.Invoke() is { } reader && _origin is { } origin)
                await ReadDetailsAsync(client, view.Card, reader, origin);
            return;
        }

        Close();
        if (action == CardAction.Play)
        {
            // Nothing is written: the owner starts the card's own playback (TvMediaCardActions.kt's onPlay).
            PlayRequested?.Invoke(target.Item);
            return;
        }

        if (!_pending.Add(target.ContentId)) return;
        var profile = client.ProfileId;
        try
        {
            if (action == CardAction.RemoveFromHome && target.HomeCard is { } card)
            {
                // Match HomeViewModel: keep the card on a failed dismissal, remove only after server acceptance.
                await client.Browse.DismissFromHomeAsync(card);
                if (_loaded && ReferenceEquals(client, Session.Client) && client.ProfileId == profile) DismissedFromHome?.Invoke(card);
            }
            else
            {
                target.Apply(CardMenu.Toggle(target.Flags, action), action);
                await CardMenu.ToggleAsync(client.Detail, target.ContentId, target.Flags, action);
            }
        }
        catch (Exception ex)
        {
            Log.Error("Card action", ex);
            if (_loaded && ReferenceEquals(client, Session.Client) && client.ProfileId == profile)
            {
                if (action != CardAction.RemoveFromHome) target.Restore();
                _menu.ShowStatus(action == CardAction.RemoveFromHome ? "Couldn't remove that from Home. Try again." : "Couldn't update that. Try again.");
            }
        }
        finally
        {
            _pending.Remove(target.ContentId);
        }
    }

    private async Task ReadDetailsAsync(SiloClient client, MediaCard card, SkylineModalDialog reader, ContentControl origin)
    {
        _reader = reader;
        reader.Dismissed += OnReaderDismissed;
        HideMenu();
        CardFocus.Release(origin, clearVisuals: false);
        CardFocus.ApplyRingOnly(origin, focused: false);
        var generation = _generation;
        var profile = client.ProfileId;
        var content = SynopsisReaderContent.FromCard(card);
        bool StillReading() => generation == _generation && _loaded && ReferenceEquals(client, Session.Client)
            && client.ProfileId == profile && ReferenceEquals(_reader, reader);

        try
        {
            // Reuse the landing hero's in-flight or cached Detail request for missing reader facts and tagline.
            var load = client.Detail.GetAsync(card.ContentId);
            if (!load.IsCompleted)
                reader.ShowReader(content with { Synopsis = "Loading details…" });

            var detail = await load;
            if (!StillReading()) return;
            content = SynopsisReaderContent.FromCard(card, detail, fillPartialFacts: true);
            if (reader.IsOpen) reader.SetReaderContent(content);
            else reader.ShowReader(content);
        }
        catch (Exception error)
        {
            Log.Info($"Card details load failed ({error.GetType().Name})");
            if (!StillReading()) return;
            content = content with { Synopsis = content.Synopsis ?? "Couldn't load details. Try again." };
            if (reader.IsOpen) reader.SetReaderContent(content);
            else reader.ShowReader(content);
        }
    }

    private void OnReaderDismissed() => Close();

    private bool Close(bool restore = true)
    {
        if (!IsOpen && _origin is null) return false;
        _generation++;
        _opening?.Cancel();
        _opening = null;
        var origin = _origin;
        var item = _target?.Item;
        HideMenu();
        if (_reader is { } reader)
        {
            _reader = null;
            reader.Dismissed -= OnReaderDismissed;
            reader.Hide();
        }
        if (origin is not null)
        {
            CardFocus.Release(origin, clearVisuals: !restore || !_loaded || !ReferenceEquals(origin.Content, item));
        }

        if (_surfaceBlocked)
        {
            _surfaceBlocked = false;
            _surface.IsHitTestVisible = _surfaceHitTestVisible;
        }

        _origin = null;
        _target = null;
        _client = null;
        if (ReferenceEquals(_active, this)) _active = null;
        if (restore && _loaded && item is not null && _restoreGridCard is not null)
        {
            _restoreGridCard(item);
        }
        else if (restore && _loaded && origin is not null)
        {
            // No geometric focus search: the exact originating container restores its rail's position.
            FocusRetry.Until(_surface, () => !_loaded || !ReferenceEquals(origin.Content, item) || origin.Focus(FocusState.Programmatic));
        }

        return true;
    }

    private void HideMenu()
    {
        if (_shellPanel is { } shellPanel)
        {
            shellPanel.PreviewKeyDown -= OnKeyDown;
            shellPanel.PreviewKeyUp -= OnKeyUp;
            _shellPanel = null;
        }
        _menu.Hide();
    }

    private void CancelPress()
    {
        _hold.Stop();
        _heldKey = null;
        _pressed = null;
        _pressedItem = null;
        _longPress = false;
    }

    private ContentControl? FocusedCard() => FindCard(FocusManager.GetFocusedElement() as DependencyObject);

    private ContentControl? FindCard(DependencyObject? element)
    {
        for (var node = element; node is not null && !ReferenceEquals(node, _page); node = VisualTreeHelper.GetParent(node))
        {
            if (node is ContentControl { Content: CardView or EpisodeView } card) return card;
        }

        return null;
    }

    private static bool IsDirection(VirtualKey key) => key is VirtualKey.Up or VirtualKey.Down or VirtualKey.Left or VirtualKey.Right
        or VirtualKey.GamepadDPadUp or VirtualKey.GamepadDPadDown or VirtualKey.GamepadDPadLeft or VirtualKey.GamepadDPadRight
        or VirtualKey.GamepadLeftThumbstickUp or VirtualKey.GamepadLeftThumbstickDown or VirtualKey.GamepadLeftThumbstickLeft or VirtualKey.GamepadLeftThumbstickRight;
}
