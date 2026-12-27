#if DEBUG_SERVER
namespace Bale.Core.Connection;

/// <summary>
/// Made-up servers and accounts for the debug server's previews of sign-in and the pages about accounts (debug-server builds
/// only): nothing of them is stored or sent (native/bale-core/src/app_session/preview.rs).
/// </summary>
public sealed class ConnectionPreview
{
    public SavedServerRegistry Servers { get; } = SavedServerRegistry.MakeUp();
}
#endif
