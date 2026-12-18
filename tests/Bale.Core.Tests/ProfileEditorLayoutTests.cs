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
    public void RustDrawsTheFieldTheRowsAndTheButtonsInOrder()
    {
        var page = Load("ProfileEditorPage.xaml");
        // Only the name's invisible twin stays in XAML; Rust draws everything else, the loading skeleton included.
        var name = page.Descendants(Ui + "TextBox").Single();
        Assert.Equal("True", (string?)name.Attribute("PreventKeyboardDisplayOnProgrammaticFocus"));
        Assert.Equal("200", (string?)name.Attribute("MaxLength"));
        Assert.Empty(page.Descendants(Ui + "PasswordBox"));
        Assert.Empty(page.Descendants(Ui + "Button"));
        var rust = Source("ProfileEditorPage.RustV2.cs");
        Assert.Contains("[EditorTarget.Pin, EditorTarget.Kids, EditorTarget.Rating, EditorTarget.Libraries]", rust);
        // No Cancel: Back leaves without saving.
        Assert.Contains("_canDelete ? [EditorTarget.Save, EditorTarget.Delete] : [EditorTarget.Save]", rust);
        Assert.Contains("if (_loading) json.WriteBoolean(\"loading\", true);", rust);
        // The on-screen keyboard's covered height goes to Rust, which keeps the focused control above it.
        Assert.Contains("_keyboard = new(occluded => _rust?.SignInKeyboard(occluded));", Source("ProfileEditorPage.xaml.cs"));
        Assert.DoesNotContain("\"top\"", rust);
    }

    [Fact]
    public void RowsSayWhatTheyHoldAndOnlyOpeningOnesShowAChevron()
    {
        var rust = Source("ProfileEditorPage.RustV2.cs");
        Assert.Contains("EditorTarget.Kids => \"Kids profile\"", rust);
        Assert.Contains("EditorTarget.Rating => \"Maximum rating\"", rust);
        Assert.Contains("if (row == EditorTarget.Kids) j.WriteBoolean(\"chevron\", false);", rust);
        var page = Source("ProfileEditorPage.xaml.cs");
        Assert.Contains("access.MaxContentRating ?? \"Any\"", page);
        Assert.Contains("_librariesError is not null && !_loadingLibraries ? \"Try again\"", page);
        Assert.Contains("Limits this profile to kid-friendly ratings and the libraries you choose.", page);
        Assert.Contains("OpenRustChoice(EditorTarget.Libraries, model, hint, ToggleLibrary, IsChecked);", page);
        Assert.Contains("PinPrompt.Show(new ProfileView(", page);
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
