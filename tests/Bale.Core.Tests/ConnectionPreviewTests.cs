using Bale.Core.Connection;

namespace Bale.Core.Tests;

public class ConnectionPreviewTests
{
    [Fact]
    public void PreviewMutationsAreDisposableAndNeverShareARegistry()
    {
        var first = new ConnectionPreview();
        var second = new ConnectionPreview();
        var original = second.Servers.Snapshot;
        var http = new Uri("http://192.0.2.10:8090");
        first.Servers.ApproveHttp(http);
        first.Servers.AddAndActivate(http);
        foreach (var entry in first.Servers.Snapshot.Entries) first.Servers.Remove(entry.Id);
        Assert.Empty(first.Servers.Snapshot.Entries);
        Assert.Equal(original.Entries, second.Servers.Snapshot.Entries);
        Assert.Equal(original.ActiveServerId, second.Servers.Active!.Id);
        Assert.True(second.Servers.RequiresHttpApproval(http));
    }
}
