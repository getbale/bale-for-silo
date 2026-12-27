using Bale.Core.Settings;

namespace Bale.Xbox.Services;

/// <summary><see cref="ISettingsMemory"/> over this device's stored settings.</summary>
internal sealed class LocalSettingsMemory : ISettingsMemory
{
    public string? Read(string setting, string viewer)
    {
        try { return StoredSettings.Remembered(setting, viewer); }
        catch (Exception) { return null; }
    }

    public void Write(string setting, string viewer, string value)
    {
        try { StoredSettings.Remember(setting, viewer, value); }
        catch (Exception ex) { Log.Info($"settings memory: write {ex.GetType().Name} {ex.Message}"); }
    }
}
