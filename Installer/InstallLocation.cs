using System;
using System.IO;
using System.Text.RegularExpressions;

namespace Kien.Installer
{
    public static class InstallLocation
    {
        public static string Validate(string requested, string existing)
        {
            if (String.IsNullOrWhiteSpace(requested) || !Regex.IsMatch(requested, @"^[a-zA-Z]:[\\/]"))
                throw new ArgumentException("Choose a folder on a local drive, for example D:\\Apps\\Kien.");
            if (requested.IndexOfAny(Path.GetInvalidPathChars()) >= 0 || requested.IndexOf('"') >= 0)
                throw new ArgumentException("The installation folder contains invalid characters.");
            var path = Path.GetFullPath(requested).TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
            var root = Path.GetPathRoot(path);
            if (String.IsNullOrEmpty(root) || String.Equals(path, root.TrimEnd('\\'), StringComparison.OrdinalIgnoreCase))
                throw new ArgumentException("Choose a folder inside the drive, rather than the drive root.");
            var windows = Environment.GetFolderPath(Environment.SpecialFolder.Windows);
            if (String.Equals(path, windows, StringComparison.OrdinalIgnoreCase) ||
                path.StartsWith(windows + "\\", StringComparison.OrdinalIgnoreCase))
                throw new ArgumentException("Choose an application folder outside the Windows directory.");
            if (!String.IsNullOrEmpty(existing) && !String.Equals(path,
                Path.GetFullPath(existing).TrimEnd('\\'), StringComparison.OrdinalIgnoreCase))
                throw new ArgumentException("Kien is already installed in another folder. Uninstall that copy before choosing a new location.");
            if (File.Exists(path)) throw new ArgumentException("Choose a folder, rather than an existing file.");
            if (Directory.Exists(path) && Directory.GetFileSystemEntries(path).Length > 0 &&
                !(File.Exists(Path.Combine(path, "Update.exe")) && File.Exists(Path.Combine(path, "current", "Kien.exe"))))
                throw new ArgumentException("Choose an empty folder or the existing Kien installation folder.");
            return path;
        }

        public static void VerifyWritable(string path)
        {
            Directory.CreateDirectory(path);
            var probe = Path.Combine(path, ".kien-install-" + Guid.NewGuid().ToString("N") + ".tmp");
            using (var stream = new FileStream(probe, FileMode.CreateNew, FileAccess.Write,
                FileShare.None, 1, FileOptions.DeleteOnClose)) { }
        }

        public static string EngineArguments(string path)
        {
            // Validate rejects quotes and drive roots, so this quoted path has no
            // embedded quote or trailing slash to change Windows argument parsing.
            return "--silent --installto \"" + path + "\"";
        }
    }
}
