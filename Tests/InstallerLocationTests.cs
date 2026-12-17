using System;
using System.IO;
using Kien.Installer;

internal static class InstallerLocationTests
{
    internal static void Run()
    {
        var parent = Path.Combine(Path.GetTempPath(), "Kien-location-" + Guid.NewGuid().ToString("N"));
        var chosen = Path.Combine(parent, "Other drive folder", "Kien");
        try
        {
            if (InstallLocation.Validate(chosen + "\\", "") != chosen)
                throw new Exception("Selected absolute folder was changed");
            InstallLocation.VerifyWritable(chosen);
            if (Directory.GetFileSystemEntries(chosen).Length != 0)
                throw new Exception("Write probe left a temporary file");
            if (InstallLocation.EngineArguments(chosen) != "--silent --installto \"" + chosen + "\"")
                throw new Exception("Installer lost spaces or selected destination");
            foreach (var invalid in new[] { "relative\\Kien", Path.GetPathRoot(chosen), Environment.GetFolderPath(Environment.SpecialFolder.Windows), chosen + "\"bad" })
                Reject(() => InstallLocation.Validate(invalid, ""));
            File.WriteAllText(Path.Combine(chosen, "unrelated.txt"), "preserve");
            Reject(() => InstallLocation.Validate(chosen, ""));
            File.Delete(Path.Combine(chosen, "unrelated.txt"));
            Directory.CreateDirectory(Path.Combine(chosen, "current"));
            File.WriteAllText(Path.Combine(chosen, "Update.exe"), "fixture");
            File.WriteAllText(Path.Combine(chosen, "current", "Kien.exe"), "fixture");
            if (InstallLocation.Validate(chosen, chosen) != chosen)
                throw new Exception("Update changed the existing install location");
            Reject(() => InstallLocation.Validate(chosen + "-elsewhere", chosen));
            Console.WriteLine("PASS installer preserves chosen folder/spaces, checks writability, rejects unsafe targets and preserves update location");
        }
        finally
        {
            // This is a unique test-owned directory beneath the system temp path.
            if (Directory.Exists(parent)) Directory.Delete(parent, true);
        }
    }

    private static void Reject(Action action)
    {
        try { action(); }
        catch (ArgumentException) { return; }
        throw new Exception("Unsafe install target was accepted");
    }
}
