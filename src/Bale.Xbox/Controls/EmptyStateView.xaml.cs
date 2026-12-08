using Bale.Core.Browse;
using Bale.Xbox.Services;
using Windows.UI.Xaml;
using Windows.UI.Xaml.Controls;

namespace Bale.Xbox.Controls;

/// <summary>
/// A media grid's empty state (MediaGridEmptyState; tvOS EmptyStateView.swift). Inert unless Library Browse's no-match
/// state offers Clear filters.
/// </summary>
public sealed partial class EmptyStateView : UserControl
{
    public EmptyStateView()
    {
        InitializeComponent();
        MessageContent.Children.Clear();
        Content = LayoutV2.ScreenCentredMessage(Title, Body, ClearFiltersButton, out var message);
        MessageBlock = message;
        MinHeight = 0;
        HorizontalContentAlignment = HorizontalAlignment.Stretch;
        VerticalContentAlignment = VerticalAlignment.Stretch;
        Margin = new Thickness(0);
    }

    internal FrameworkElement MessageBlock { get; }

    internal void MoveToViewport(Panel previousHost, Grid viewport)
    {
        previousHost.Children.Remove(this);
        Margin = new Thickness(0);
        VerticalAlignment = VerticalAlignment.Stretch;
        viewport.Children.Add(this);
    }

    /// <summary>Clear filters was pressed (TVLibraryGridView.swift:293-299).</summary>
    public event Action? ClearFiltersRequested;

    public bool OffersClearFilters => Visibility == Visibility.Visible && ClearFiltersButton.Visibility == Visibility.Visible;

    internal XamlFocusRouter.Binding? RouterAction() =>
        OffersClearFilters ? XamlFocusRouter.Controls("clear-filters", [ClearFiltersButton]) : null;

    internal bool FocusClearFilters() => OffersClearFilters && ClearFiltersButton.Focus(FocusState.Programmatic);

    /// <summary>Shows <paramref name="state"/>, or hides the view for null.</summary>
    public void Show(MediaGridEmptyState? state)
    {
        if (state is null)
        {
            Visibility = Visibility.Collapsed;
            ClearFiltersButton.Visibility = Visibility.Collapsed;
            return;
        }


        Title.Text = state.Title;
        Body.Text = state.Body ?? string.Empty;
        Body.Visibility = state.Body is null ? Visibility.Collapsed : Visibility.Visible;
        ClearFiltersButton.Visibility = state.ClearFilters ? Visibility.Visible : Visibility.Collapsed;
        Visibility = Visibility.Visible;
    }

    private void OnClearFiltersClick(object sender, RoutedEventArgs e) => ClearFiltersRequested?.Invoke();
}
