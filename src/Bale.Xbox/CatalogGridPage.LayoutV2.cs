using Bale.Xbox.Services;
using Windows.UI.Text;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox;

public sealed partial class CatalogGridPage
{
#if DEBUG_SERVER
    internal MediaGrid DebugGrid => _grid;
    internal FrameworkElement DebugGridTitle => PageTitle;
    internal FrameworkElement? DebugEmptyMessage => EmptyState.MessageBlock;
#endif

    private readonly Grid _alignedHeader = new();
    private readonly Canvas _loadingTitle = new() { IsHitTestVisible = false, Visibility = Visibility.Collapsed };
    private readonly TextBlock _alignedCount = new() { Visibility = Visibility.Collapsed };

    private void ConfigureAlignedGrid()
    {
        var tokens = LayoutV2.Tokens;
        UseLayoutRounding = false;
        _grid.UseAlignedRows();

        var titleLine = new Grid
        {
            Height = tokens.PageTitle.LineHeight,
            ColumnSpacing = tokens.GapMedium,
            Margin = new Thickness(tokens.ContentLeft, tokens.GridTitleLine.Top,
                tokens.Platform.Width - tokens.ContentRight, 0),
        };
        titleLine.ColumnDefinitions.Add(new ColumnDefinition());
        titleLine.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var controls = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            // No Spacing: it also counts collapsed children, which pushed the pills off the content's right edge.
            VerticalAlignment = VerticalAlignment.Center,
        };
        Grid.SetColumn(controls, 1);

        CatalogHeader.Children.Clear();
        LayoutV2.TextLine(PageTitle, tokens.PageTitle);
        PageTitle.FontFamily = LayoutV2.Inter;
        PageTitle.FontWeight = FontWeights.Bold;
        PageTitle.Margin = new Thickness(0);
        var title = new Grid
        {
            HorizontalAlignment = HorizontalAlignment.Left,
            ColumnSpacing = tokens.GapMedium,
        };
        title.ColumnDefinitions.Add(new ColumnDefinition());
        title.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        LayoutV2.TextLine(_alignedCount, tokens.Body);
        _alignedCount.FontFamily = LayoutV2.Inter;
        _alignedCount.Foreground = LayoutV2.CaptionColor;
        _alignedCount.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn(_alignedCount, 1);
        title.Children.Add(PageTitle);
        title.Children.Add(_alignedCount);
        titleLine.Children.Add(title);

        LayoutV2.CentreError(ErrorPanel, ErrorMessage, RetryButton, ErrorClearFiltersButton);

        ToolbarSlot.Margin = new Thickness(tokens.GapSmall, 0, 0, 0);
        PersonalMediaKinds.Margin = new Thickness(0);
        foreach (var button in new[] { PersonalMovies, PersonalTvShows })
            LayoutV2Pill.Attach(button, V2PillTemplateSource.Template);
        PersonalMediaKinds.Loaded += (_, _) =>
        {
            if (PersonalMediaKinds.ItemsPanelRoot is StackPanel panel) panel.Spacing = tokens.GapSmall;
        };
        controls.Children.Add(PersonalMediaKinds);
        controls.Children.Add(ToolbarSlot);
        LayoutV2.TextLine(ShelfLabel, tokens.Caption);
        ShelfLabel.MaxWidth = tokens.GridShelfLabelMaxWidth;
        controls.Children.Add(ShelfLabel);
        titleLine.Children.Add(controls);

        // The fallback note uses the gap before the title without moving the title or the art lines.
        PersonalInlineHeader.Children.Remove(SavedListCaption);
        LayoutV2.TextLine(SavedListCaption, tokens.Caption);
        SavedListCaption.FontFamily = LayoutV2.Inter;
        SavedListCaption.Foreground = LayoutV2.CaptionColor;
        SavedListCaption.VerticalAlignment = VerticalAlignment.Top;
        SavedListCaption.Margin = new Thickness(tokens.ContentLeft,
            tokens.GridTitleLine.Top - tokens.GapSmall - tokens.Caption.LineHeight,
            tokens.Platform.Width - tokens.ContentRight, 0);

        // The fixed header is outside the masked viewport. Only focusable chrome occupies its hit-test surface.
        _alignedHeader.Height = tokens.GridTitleLine.Bottom;
        _alignedHeader.VerticalAlignment = VerticalAlignment.Top;
        titleLine.VerticalAlignment = VerticalAlignment.Top;
        _alignedHeader.Children.Add(titleLine);
        _alignedHeader.Children.Add(_loadingTitle);
        _alignedHeader.Children.Add(SavedListCaption);
        ContentArea.Children.Insert(1, _alignedHeader);
        Cards.RegisterPropertyChangedCallback(VisibilityProperty, (_, _) => _alignedHeader.Visibility = Cards.Visibility);
        _alignedHeader.Visibility = Cards.Visibility;
        Cards.Header = new Grid { Height = MediaGrid.AlignedSlotsInset, IsHitTestVisible = false };
    }

    private void ShowSavedListCaption(bool show)
    {
        SavedListCaption.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
    }
}
