using System;
using System.IO;

internal static class FakeEngine
{
    private static int Main(string[] args)
    {
        if (Environment.GetEnvironmentVariable("KIEN_INSTALLER_TEST_FAIL") == "1") return 23;
        var at = Array.IndexOf(args, "--installto");
        if (at < 0 || at + 1 >= args.Length) return 24;
        var target = Path.GetFullPath(args[at + 1]);
        var testRoot = Environment.GetEnvironmentVariable("KIEN_INSTALLER_TEST_ROOT");
        // A routing bug must never let this fixture touch an actual install.
        if (String.IsNullOrEmpty(testRoot) || !target.StartsWith(testRoot + "\\", StringComparison.OrdinalIgnoreCase)) return 25;
        Directory.CreateDirectory(Path.Combine(target, "current"));
        File.WriteAllText(Path.Combine(target, "current", "Kien.exe"), "test fixture");
        File.WriteAllText(Path.Combine(target, "Update.exe"), "test fixture");
        File.WriteAllText(Path.Combine(target, "received-location.txt"), args[at + 1]);
        return 0;
    }
}
