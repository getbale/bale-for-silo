using Bale.Core.Layout;

namespace Bale.Core.Tests;

public class DialogSafeAnswerTests
{
    [Theory]
    [InlineData(DialogKind.Confirmation, "Cancel")]
    [InlineData(DialogKind.Leave, "Stay")]
    [InlineData(DialogKind.Link, "Done")]
    [InlineData(DialogKind.Reader, "Close")]
    [InlineData(DialogKind.Pin, "Close")]
    public void BackAnswersEachKindWithItsSafeChoice(DialogKind kind, string answer) =>
        Assert.Equal(answer, DialogSafeAnswer.For(kind));

    [Fact]
    public void NoKindIsAnsweredWithAnActionThatChangesSomething()
    {
        foreach (var kind in Enum.GetValues<DialogKind>())
            Assert.DoesNotContain(DialogSafeAnswer.For(kind), new[] { "Leave", "Sign Out", "Delete profile", "Remove", "Connect", "Reset" });
    }

    [Fact]
    public void ToastTextIsTheSpecs() => Assert.Equal("This couldn't open", DialogSafeAnswer.CouldNotOpen);
}
