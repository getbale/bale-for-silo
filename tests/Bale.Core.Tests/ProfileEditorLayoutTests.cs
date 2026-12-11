using System.Xml.Linq;
using Bale.Core.Api.Models;
using Bale.Core.Profiles;

namespace Bale.Core.Tests;

/// <summary>Source and XAML checks only (ui-pages.md B.2 item 10): Linux cannot render or compile UWP.</summary>
public sealed class ProfileEditorLayoutTests
{
    private static readonly XNamespace Ui = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";
    private static readonly XNamespace Xaml = "http://schemas.microsoft.com/winfx/2006/xaml";
    private static XElement Load(string name) => XDocument.Load(Path.Combine(AppContext.BaseDirectory, name)).Root!;
    private static string Source(string name) => File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "xbox-src", name));
    private static XElement Named(XElement root, string name) => root.Descendants().Single(element => (string?)element.Attribute(Xaml + "Name") == name);

    [Fact]
    public void ColumnHoldsTheFieldTheRowsAndTheButtonsInOrder()
    {
        var page = Load("ProfileEditorPage.xaml");
        string[] Names(string host) => Named(page, host).Elements().Select(element => element.Attribute(Xaml + "Name")!.Value).ToArray();
        Assert.Equal(["Title", "NameField", "Rows", "FormActions"], Names("Form"));
        Assert.Equal(["PinRow", "KidsRow", "RatingRow", "LibrariesRow"], Names("Rows"));
        // No Cancel: Back leaves without saving. Long labels wrap instead of being cut off.
        Assert.Equal(["SaveButton", "DeleteButton"], Names("FormActions"));
        Assert.Equal("FlowRow", Named(page, "FormActions").Name.LocalName);
        var name = page.Descendants(Ui + "TextBox").Single();
        Assert.Equal("True", (string?)name.Attribute("PreventKeyboardDisplayOnProgrammaticFocus"));
        Assert.Equal("200", (string?)name.Attribute("MaxLength"));
        Assert.Empty(page.Descendants(Ui + "PasswordBox"));
        // The on-screen keyboard shortens only the column.
        Assert.DoesNotContain(Named(page, "ColumnLayout").Descendants(), element => element == Named(page, "Card"));
        Assert.Contains("_keyboard = new(ColumnLayout);", Source("ProfileEditorPage.xaml.cs"));
    }

    [Fact]
    public void RowsSayWhatTheyHoldAndOnlyOpeningOnesShowAChevron()
    {
        var layout = Source("ProfileEditorPage.LayoutV2.cs");
        Assert.Contains("Row(KidsRow, \"Kids profile\", opens: false)", layout);
        Assert.Contains("Row(RatingRow, \"Maximum rating\")", layout);
        var page = Source("ProfileEditorPage.xaml.cs");
        Assert.Contains("access.MaxContentRating ?? \"Any\"", page);
        Assert.Contains("_librariesError is not null && !_loadingLibraries ? \"Try again\"", page);
        Assert.Contains("Limits this profile to kid-friendly ratings and the libraries you choose.", page);
        Assert.Contains("_options.ShowChecks(LibrariesRow", page);
        Assert.Contains("PinPrompt.Show(new ProfileView(", page);
    }

    [Fact]
    public void FocusStaysInTheColumnAndReachesThePictureAndBack()
    {
        var source = Source("ProfileEditorPage.LayoutV2.cs");
        Assert.Contains("if (next >= row.Length) Move(ChangePictureButton);", source);
        Assert.Contains("if (horizontal < 0) Move(_lastInColumn ?? NameBox);", source);
        Assert.Contains("else if (vertical < 0) BackBar.FocusFrom(current);", source);
        Assert.Contains("if (to < 0) BackBar.FocusFrom(current);", source);
        Assert.Contains("else if (to < rows.Count) Move(rows[to][0]);", source);
    }

    [Fact]
    public void ThePicturePageKeepsTheHouseholdUnlockedAndTheHalfFilledForm()
    {
        var editor = Source("ProfileEditorPage.xaml.cs");
        Assert.Contains("args.SourcePageType != typeof(ProfilesPage) && args.SourcePageType != typeof(ProfilePicturePage)", editor);
        Assert.Contains("request.Draft = _form;", editor);
        Assert.Contains("args.NavigationMode == NavigationMode.Back ? request.Draft : null", editor);
        var picture = Source("ProfilePicturePage.xaml.cs");
        Assert.Contains("if (args.SourcePageType != typeof(ProfileEditorPage)) _household?.Repository.Management.End();", picture);
        // Looking at another style leaves the form alone: only Select on a picture or on Initials changes it.
        Assert.Equal(1, picture.Split("_form.SelectAvatar(").Length - 1);
        Assert.Equal(1, picture.Split("_form.SelectStyle(").Length - 1);
        Assert.DoesNotContain("_form.Shuffle(", picture);
    }

    [Fact]
    public void DeletingAProfileAsksFirstAndForgetsTheDeletedSelection()
    {
        var source = Source("ProfileEditorPage.xaml.cs");
        Assert.Contains("ProfileManagementGate.CanDelete(profile)", source);
        Assert.Contains("DeletePrompt.ShowDeleteProfile(", source);
        Assert.Contains("DeletePrompt.Confirmed += OnDeleteConfirmed;", source);
        var delete = source[source.IndexOf("private async void OnDeleteConfirmed()", StringComparison.Ordinal)..source.IndexOf("private void ReturnToPicker()", StringComparison.Ordinal)];
        var request = delete.IndexOf("Repository.DeleteAsync(", StringComparison.Ordinal);
        Assert.True(request >= 0 && request < delete.IndexOf("AppSettings.ProfileId = null;", StringComparison.Ordinal));
        Assert.Contains("Session.ProfileName = null;", delete);
        Assert.Contains("Session.Persist();", delete);
        Assert.Contains("ReturnToPicker();", delete);
    }

    [Fact]
    public void AssignableLibrariesHideReadingMediaAndPreserveServerOrder()
    {
        UserLibrary[] libraries = [
            new() { Id = "music", Type = "music", SortOrder = 4 },
            new() { Id = "books", Type = "books", SortOrder = 0 },
            new() { Id = "shows", Type = "shows", SortOrder = 2 },
            new() { Id = "audio", Type = "audiobook", SortOrder = 3 },
            new() { Id = "comics", Type = "comic", SortOrder = 1 },
            new() { Id = "movies", Type = "movies", SortOrder = 1 },
            new() { Type = "movies", SortOrder = 0 },
        ];
        Assert.Equal(["movies", "shows", "audio", "music"], ProfileLibraries.ShownOnTv(libraries).Select(library => library.Id));
    }
}
