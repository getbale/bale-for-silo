using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;
using Windows.UI.Xaml.Controls.Primitives;

namespace Bale.Xbox;

public sealed partial class SearchPage
{
#if DEBUG_SERVER
    internal MediaGrid DebugGrid => _results;
    internal FrameworkElement? DebugEmptyMessage => _emptyMessage;
#endif

    private StackPanel? _emptyMessage;

    private void ConfigureAlignedSearch()
    {
        var tokens = LayoutV2.Tokens;
        UseLayoutRounding = false;
        _results.UseAlignedRows(() => PeopleSection.Visibility == Visibility.Visible
            ? PeopleSection.ActualHeight + PeopleSection.Margin.Top + PeopleSection.Margin.Bottom : 0);

        SearchHeader.Margin = new Thickness(0);
        SearchHeader.Children.Remove(SearchFieldGroup);
        SearchHeader.Children.Remove(Filters);
        SearchHeader.Children.Remove(Status);
        var line = new Grid
        {
            Height = tokens.ButtonHeight,
            Margin = new Thickness(tokens.ContentLeft, tokens.SearchHeaderTop,
                tokens.Platform.Width - tokens.ContentRight, 0),
            ColumnSpacing = tokens.GapSmall,
            VerticalAlignment = VerticalAlignment.Top,
        };
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        line.ColumnDefinitions.Add(new ColumnDefinition());
        line.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        QueryBox.Width = tokens.SearchFieldWidth;
        QueryBox.Height = tokens.ButtonHeight;
        QueryBox.MinHeight = 0;
        QueryBox.FontSize = tokens.Body.Size;
        QueryBox.FontFamily = LayoutV2.Inter;
        QueryBox.CornerRadius = new CornerRadius(tokens.ButtonRadius);
        QueryBox.Padding = new Thickness(0, 0, tokens.GapMedium, 0);
        ClearButton.Width = ClearButton.Height = tokens.PillHeight;
        ClearButton.CornerRadius = new CornerRadius(tokens.TabRadius);
        ClearButton.VerticalAlignment = VerticalAlignment.Center;
        ClearButton.Margin = new Thickness(tokens.GapSmall, 0, 0, 0);

        LayoutV2.TextLine(Status, tokens.Caption);
        Status.MinHeight = 0;
        Status.FontFamily = LayoutV2.Inter;
        Status.Foreground = LayoutV2.CaptionColor;
        Status.Margin = new Thickness(0);
        Status.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn(Status, 1);
        Filters.Margin = new Thickness(0);
        Filters.VerticalAlignment = VerticalAlignment.Center;
        Grid.SetColumn(Filters, 2);

        line.Children.Add(SearchFieldGroup);
        line.Children.Add(Status);
        line.Children.Add(Filters);
        SearchRoot.Children.Remove(LoadingTiles);
        SearchRoot.Children.Add(LoadingTiles);
        SearchRoot.Children.Add(line);
        SearchHeader.Children.Insert(0, new Grid { Height = MediaGrid.AlignedSlotsInset, IsHitTestVisible = false });

        // The optional People rail is a scrollable lead-in. Its full height offsets every result row.
        PeopleSection.Margin = new Thickness(-LayoutV2.Poster.SideInset, 0, -LayoutV2.Poster.TrailingInset, tokens.GapMedium);

        SearchFeedbackContent.Children.Clear();
        EmptyState.Children.Clear();
        SearchHeader.Children.Remove(EmptyState);
        // The v1 icon + text columns would hold the message in the narrow first column at the left edge.
        EmptyState.ColumnDefinitions.Clear();
        EmptyState.Margin = new Thickness(0);
        EmptyState.VerticalAlignment = VerticalAlignment.Stretch;
        EmptyState.Children.Add(LayoutV2.ScreenCentredMessage(EmptyTitle, EmptyBody, RetryButton, out var message));
        _emptyMessage = message;
        SearchRoot.Children.Add(EmptyState);
    }

    private void OnSearchFilterLoaded(object sender, RoutedEventArgs e)
    {
        if (!LayoutV2.Enabled || sender is not ToggleButton filter) return;
        LayoutV2Pill.Attach(filter, V2PillTemplateSource.Template);
        filter.Margin = new Thickness(LayoutV2.Tokens.GapSmall, 0, 0, 0);
    }
}
