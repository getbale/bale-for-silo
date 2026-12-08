#if DEBUG_SERVER
using System.Globalization;
using Bale.Core.Layout;
using Bale.Xbox.Controls;
using Windows.Foundation;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;
using Windows.UI.Xaml.Input;
using Windows.UI.Xaml.Media;
using Check = Bale.Core.Layout.LayoutCheck;

namespace Bale.Xbox.Services;

/// <summary>
/// The elements of a page that layout-check measures; the page picks them by x:Name (BrowsePage.LayoutCheck.cs,
/// DetailPage.LayoutCheck.cs), the hero layer supplies the info box.
/// </summary>
internal sealed record DebugLayoutCheckParts(
    LayoutCheckPage Page,
    FrameworkElement? FirstRow,
    MediaRail? FirstRail,
    LayoutCardShape? Shape,
    FrameworkElement? Following,
    string? FollowingName,
    FrameworkElement? ActionRow = null,
    IReadOnlyList<(string Name, ButtonBase Button)>? Buttons = null);

/// <summary>
/// bale-debug.sh layout-check: measures the resting layout v2 page (info box, first-row line and cards, content edges,
/// button centre lines, focus rings, the following section) and compares it with LayoutTokens through
/// Bale.Core.Layout.LayoutCheck. Bounds are window coordinates in epx, as GET /tree prints them.
/// </summary>
internal sealed partial class DebugServer
{
    private const string LayoutCheckUsage =
        "usage: GET /layout-check?page=auto|home|library|foryou|detail-movie|detail-series|grid&tolerance=0..4\n";

    // Card, episode and trailer templates name their rings; LayoutV2.Button names the ring of a v2 button ButtonFocusRing.
    private static readonly string[] FocusRingNames = ["FocusRing", "EpisodeFocusRing", "TrailerFocusRing", "ButtonFocusRing"];

    private static async Task<(string Status, string Body)> OnUiLayoutCheckAsync(IReadOnlyDictionary<string, string> query)
    {
        (string Status, string Body)? report = null;
        var body = await OnUiAsync(() => (report = LayoutCheckReport(query)).Value.Body);
        // OnUiAsync answers "error: ..." when the check threw on the UI thread.
        return report is { } done ? done : ("500 Internal Server Error", body + "\n");
    }

    private static (string Status, string Body) LayoutCheckReport(IReadOnlyDictionary<string, string> query)
    {
        if (query.Keys.Any(key => key is not ("page" or "tolerance"))) return ("400 Bad Request", LayoutCheckUsage);
        var requested = query.GetValueOrDefault("page") ?? "auto";
        LayoutCheckPage? forced = null;
        if (requested != "auto")
        {
            if (!Check.TryParsePage(requested, out var named)) return ("400 Bad Request", LayoutCheckUsage);
            forced = named;
        }

        var tolerance = Check.DefaultTolerance;
        if (query.TryGetValue("tolerance", out var toleranceText)
            && !(double.TryParse(toleranceText, NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out tolerance)
                && tolerance <= Check.MaximumTolerance))
            return ("400 Bad Request", LayoutCheckUsage);

        if (!LayoutV2.Enabled) return ("200 OK", "layout v2 is off\n");

        var page = CurrentPage(out _);
        DebugLayoutCheckParts? parts;
        switch (page)
        {
            case CatalogGridPage catalog:
                return GridLayoutCheck(requested, forced, catalog.DebugGrid, catalog.DebugGridTitle, catalog.DebugEmptyMessage, tolerance);
            case SearchPage search:
                return GridLayoutCheck(requested, forced, search.DebugGrid, null, search.DebugEmptyMessage, tolerance);
            case BrowsePage browse:
                if (forced is LayoutCheckPage.DetailMovie or LayoutCheckPage.DetailSeries)
                    return ("409 Conflict", $"page={requested}, but the app shows a landing (BrowsePage)\n");
                var landing = browse.DebugLayoutCheckPage;
                if (forced is { } named && named != landing)
                    return ("409 Conflict", $"page={requested}, but the app shows {Check.PageName(landing)}\n");
                parts = browse.DebugLayoutCheckParts(landing);
                break;
            case DetailPage detail:
                if (forced is LayoutCheckPage.Home or LayoutCheckPage.Library or LayoutCheckPage.ForYou)
                    return ("409 Conflict", $"page={requested}, but the app shows Detail\n");
                parts = detail.DebugLayoutCheckParts();
                if (parts is not null && forced is { } expected && expected != parts.Page)
                    return ("409 Conflict", $"page={requested}, but this Detail page is {Check.PageName(parts.Page)}\n");
                break;
            default:
                return ("409 Conflict", $"layout-check covers landings, Detail, Catalog grids and Search; the app shows {page?.GetType().Name ?? "none"}\n");
        }

        if (parts is null) return ("409 Conflict", "the page has no first row yet; run wait loaded and try again\n");
        var elements = LayoutCheckElements(parts);
        return ("200 OK", Check.Run(LayoutV2.Tokens, parts.Page, parts.Shape, elements, tolerance).Format());
    }

    private static (string Status, string Body) GridLayoutCheck(string requested, LayoutCheckPage? forced,
        MediaGrid grid, FrameworkElement? title, FrameworkElement? emptyMessage, double tolerance)
    {
        if (forced is not null and not LayoutCheckPage.Grid)
            return ("409 Conflict", $"page={requested}, but the app shows a grid\n");

        var tokens = LayoutV2.Tokens;
        var offset = grid.Scroller?.VerticalOffset ?? 0;
        var empty = emptyMessage is not null && IsShown(emptyMessage) ? Box(Bounds(emptyMessage, null)) : (LayoutBox?)null;
        if (grid.Count == 0 && empty is null)
            return ("409 Conflict", "the grid has no results or empty state yet; run wait loaded and try again\n");

        var lastPair = Math.Max(0, (grid.Count - 1) / tokens.Poster.Count - 1);
        var firstRow = Math.Clamp((int)Math.Round((offset - grid.AlignedLeadHeight) / tokens.GridRowPitch), 0, lastPair);
        var firstIndex = firstRow * tokens.Poster.Count;
        var art = new LayoutBox?[Math.Clamp(grid.Count - firstIndex, 0, 2 * tokens.Poster.Count)];
        foreach (var container in grid.Containers())
        {
            if (grid.IndexAtSource(container) is not { } index || index < firstIndex || index >= firstIndex + art.Length)
                continue;
            if (container.ContentTemplateRoot is FrameworkElement root && Named(root, "Art") is { } image)
                art[index - firstIndex] = Box(Bounds(image, null));
        }
        var checkTitle = title is not null;
        var titleBox = checkTitle && title is not null && IsShown(title) ? Box(Bounds(title, null)) : (LayoutBox?)null;
        double? pitchError = grid.Count > 0 ? offset - grid.AlignedLeadHeight - firstRow * tokens.GridRowPitch : null;
        return ("200 OK", Check.RunGrid(tokens, checkTitle, titleBox, pitchError, art, empty, tolerance).Format());
    }

    private static List<LayoutElement> LayoutCheckElements(DebugLayoutCheckParts parts)
    {
        var elements = new List<LayoutElement>();
        void Add(LayoutPart part, string name, FrameworkElement? element)
        {
            if (element is not null && IsShown(element)) elements.Add(new(part, name, Box(Bounds(element, null))));
        }

        var hero = (Window.Current.Content as PageFrame)?.DebugHeroLayer;
        if (hero is not null && IsShown(hero))
        {
            var editorial = hero.EditorialBlock;
            Add(LayoutPart.LogoSlot, "TitleSlot", editorial.TitleContainer);
            Add(LayoutPart.Metadata, "MetadataRow", Named(editorial, "MetadataRow"));
            Add(LayoutPart.Synopsis, "SynopsisButton", editorial.OverviewButton);
            Add(LayoutPart.Details, "CreditLine", editorial.Credit);
        }

        Add(LayoutPart.ActionRow, "Actions", parts.ActionRow);
        Add(LayoutPart.FirstRow, parts.FirstRow?.Name ?? "first row", parts.FirstRow);
        foreach (var (name, button) in parts.Buttons ?? [])
        {
            if (!IsShown(button)) continue;
            Add(LayoutPart.Button, name, button);
            Add(LayoutPart.ButtonIcon, name, Descendants(button).OfType<FontIcon>().FirstOrDefault(IsShown));
            foreach (var label in Labels(button))
            {
                var bounds = Bounds(label, null);
                elements.Add(new(LayoutPart.ButtonLabel, name, Box(bounds), bounds.Y + label.BaselineOffset));
            }
        }

        // A ListView row at rest is unscrolled: its containers, left to right, are slots 1, 2, ... and the faded next card.
        // A rail-model row numbers its pooled views by model index from the first full slot at the offset it shows, so a
        // scrolled row skips the faded card on its left and checks the same slots (LayoutCheckRailSlots).
        var number = 0;
        foreach (var container in FirstRowCards(parts.FirstRail))
        {
            var card = (container as ContentControl)?.ContentTemplateRoot as FrameworkElement ?? container;
            var bounds = Bounds(card, null);
            if (bounds.X + bounds.Width <= 0 || bounds.X >= Window.Current.Bounds.Width) continue;
            var name = $"card {++number}";
            Add(LayoutPart.Card, name, card);
            Add(LayoutPart.CardArt, name, Named(card, "Art") ?? Named(card, "CardSurface"));
        }

        Add(LayoutPart.FollowingSection, parts.FollowingName ?? "next", parts.Following);

        var roots = new List<FrameworkElement>();
        if (Window.Current.Content is FrameworkElement root) roots.Add(root);
        if (hero is not null) roots.Add(hero);
        var captionClips = new HashSet<FrameworkElement>();
        foreach (var element in roots.SelectMany(start => VisibleElements(start)).Distinct())
        {
            if (element is TextBlock { Text.Length: > 0 } text && !CardCaptionScroll.IsReplacing(text) && IsOnScreen(text)
                && !Ancestors(text).Skip(1).OfType<FontIcon>().Any())
            {
                // The focused caption's marquee (CardCaptionScroll) moves copies of the text through a clip box the size
                // of the caption: what shows is that box, never where the moving copies are at this moment.
                if (Ancestors(text).OfType<FrameworkElement>().FirstOrDefault(node => node.Name == CardCaptionScroll.ClipName) is { } clip)
                {
                    if (captionClips.Add(clip))
                        elements.Add(new(LayoutPart.Text, DebugScreenText.Compact(text.Text, 40), Box(Bounds(clip, null))));
                    continue;
                }
                elements.Add(new(LayoutPart.Text, DebugScreenText.Compact(text.Text, 40), TextBox(text)));
            }
            else if (FocusRingNames.Contains(element.Name) && IsOnScreen(element))
                elements.Add(new(LayoutPart.FocusRing, RingOwner(element), Box(Bounds(element, null))));
        }

        return elements;
    }

    /// <summary>A button's visible labels: its TextBlocks outside the icon's own glyph text.</summary>
    private static IEnumerable<TextBlock> Labels(ButtonBase button) =>
        Descendants(button).OfType<TextBlock>().Where(label => label.Text.Length > 0 && IsShown(label)
            && !Ancestors(label).TakeWhile(node => !ReferenceEquals(node, button)).OfType<FontIcon>().Any());

    /// <summary>The text's own extent: a stretched TextBlock is wider than the text it draws.</summary>
    private static LayoutBox TextBox(TextBlock text)
    {
        var bounds = Bounds(text, null);
        var width = Math.Min(bounds.Width, Math.Max(0, text.DesiredSize.Width - text.Margin.Left - text.Margin.Right));
        var offset = text.TextAlignment switch
        {
            TextAlignment.Center => (bounds.Width - width) / 2,
            TextAlignment.Right => bounds.Width - width,
            _ => 0,
        };
        return new(bounds.X + offset, bounds.Y, width, bounds.Height);
    }

    private static string RingOwner(FrameworkElement ring) =>
        Ancestors(ring).Skip(1).OfType<Control>().FirstOrDefault() is { } owner
            ? AutomationName(owner) ?? owner.GetType().Name
            : ring.Name;

    private static string? AutomationName(Control control) =>
        Windows.UI.Xaml.Automation.AutomationProperties.GetName(control) is { Length: > 0 } name ? name
            : string.IsNullOrEmpty(control.Name) ? null : control.Name;

    private static LayoutBox Box(Rect bounds) => new(bounds.X, bounds.Y, bounds.Width, bounds.Height);

    /// <summary>Laid out, and neither it nor any ancestor hidden or fully transparent.</summary>
    private static bool IsShown(FrameworkElement element) =>
        element.ActualWidth > 0 && element.ActualHeight > 0
        && Ancestors(element).OfType<UIElement>().All(node => node.Visibility == Visibility.Visible && node.Opacity > 0);

    /// <summary>
    /// A row or section for LayoutCheck.PickRows: its heading's top (else its own), whether its heading, card art or (with
    /// neither) itself shows inside every scroll viewport above it, and whether it holds focus. Layout v2 hides the rows
    /// above the focused one only by the landing scroller's viewport, which starts at the first-row line; this reads no
    /// Composition visual, since asking XAML for an element's visual changes how it is rendered.
    /// </summary>
    internal static LayoutRowCandidate RowCandidate(string name, FrameworkElement section, FrameworkElement? heading, MediaRail? rail)
    {
        var shownHeading = heading is not null && IsShown(heading) ? heading : null;
        var visible = IsShown(section) && (shownHeading is not null && IsOnScreen(shownHeading)
            || CardArt(rail).Any(IsOnScreen)
            || shownHeading is null && rail is null && IsOnScreen(section));
        var focused = FocusManager.GetFocusedElement() is DependencyObject focus
            && Ancestors(focus).Any(node => ReferenceEquals(node, section));
        return new(name, TopOf(shownHeading ?? section), visible, focused);
    }

    /// <summary>The first row's shown card containers in slot order (see the caller).</summary>
    private static IEnumerable<FrameworkElement> FirstRowCards(MediaRail? rail)
    {
        var shown = (rail?.CardContainers ?? []).OfType<FrameworkElement>().Where(IsShown).ToList();
        if (rail?.ModelView is not { } view) return shown.OrderBy(LeftOf);
        var indices = shown.Select(container => container is RailItem item ? item.Index : -1).ToList();
        return LayoutCheckRailSlots.Order(indices, view.DebugShownOffset, view.DebugPitch).Select(position => shown[position]);
    }

    /// <summary>The shown card art boxes of a rail, left to right.</summary>
    private static IEnumerable<FrameworkElement> CardArt(MediaRail? rail) =>
        (rail?.CardContainers ?? [])
            .OfType<FrameworkElement>()
            .Select(container => (container as ContentControl)?.ContentTemplateRoot as FrameworkElement ?? container)
            .Select(card => Named(card, "Art") ?? Named(card, "CardSurface"))
            .OfType<FrameworkElement>().Where(IsShown);

    internal static IEnumerable<FrameworkElement> Descendants(DependencyObject root)
    {
        for (var i = 0; i < VisualTreeHelper.GetChildrenCount(root); i++)
        {
            var child = VisualTreeHelper.GetChild(root, i);
            if (child is FrameworkElement element) yield return element;
            foreach (var descendant in Descendants(child)) yield return descendant;
        }
    }

    internal static FrameworkElement? Named(DependencyObject root, string name) =>
        Descendants(root).FirstOrDefault(element => element.Name == name);

    internal static double LeftOf(FrameworkElement element) => Bounds(element, null).X;

    internal static double TopOf(FrameworkElement element) => Bounds(element, null).Y;
}
#endif
