using System.Text.Json;
using Bale.Core.Native;

namespace Bale.Xbox.Services;

/// <summary>
/// What the way between the pages asks for that only the host can do (native/bale-app/src/navigation/host.rs's <c>Call</c>). What takes
/// a while is told when it is over (<see cref="WindowEvent"/>).
/// </summary>
internal static partial class PagesWindow
{
    private static byte[] Call(JsonElement call)
    {
        switch (Text(call, "call"))
        {
            case "shell_comes":
                ShellComes();
                return WindowAnswer.Done();
            default:
                return WindowAnswer.NotDone;
        }
    }

    private static void ShellComes()
    {
        Log.Info("Shell: navigated to ");
    }
}
