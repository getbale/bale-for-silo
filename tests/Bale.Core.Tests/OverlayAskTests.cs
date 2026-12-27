using System.Text;
using System.Text.Json.Nodes;
using Bale.Core.Native;

namespace Bale.Core.Tests;

/// <summary>The layer over every page reads what the host asks: native/bale-app's test holds it to the same samples.</summary>
public class OverlayAskTests
{
    [Fact]
    public void WhatIsAskedIsWhatTheLayerReads()
    {
        var samples = JsonNode.Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "AppData", "overlays.json")))!["asks"]!.AsArray();
        byte[][] asks =
        [
            OverlayAsk.Window(960, 540, 2),
            OverlayAsk.Accent(0xFF4CAF50),
            OverlayAsk.Power(isOn: false),
            OverlayAsk.Toast("Request sent", "Soon", isDone: true),
            OverlayAsk.Toast("Playback ended", null, isDone: false),
            OverlayAsk.Room(3, new OverlayRoom(IsShell: true, 881, 27.001, 28, 28, 590.5)),
            OverlayAsk.Room(3, null),
            OverlayAsk.IsShowing(3),
            OverlayAsk.HideToast(3),
            OverlayAsk.Leave(),
            OverlayAsk.SignOut("Sign out of viewer?", "You can sign in again.", "Sign out"),
            OverlayAsk.CloseQuestion(4),
            OverlayAsk.IsOpen(),
            OverlayAsk.Back(),
            OverlayAsk.HasFocus(true),
            OverlayAsk.Code(4, "<svg/>"),
            OverlayAsk.Code(4, null),
            OverlayAsk.LinkOpened(4, isOpened: true),
            OverlayAsk.FailDialogs(isOn: true),
            OverlayAsk.CardStatus("Couldn't update that."),
        ];
        Assert.Equal(samples.Count, asks.Length);
        foreach (var (sample, ask) in samples.Zip(asks))
        {
            var made = JsonNode.Parse(Encoding.UTF8.GetString(ask));
            Assert.True(JsonNode.DeepEquals(sample, made), $"expected {sample!.ToJsonString()}, made {made!.ToJsonString()}");
        }
    }
}
