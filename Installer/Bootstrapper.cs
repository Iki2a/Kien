using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("Kien Setup")]
[assembly: AssemblyProduct("Kien")]
[assembly: AssemblyDescription("a floating notch for Windows")]
[assembly: AssemblyCompany("Iki2a")]

namespace Kien.Installer
{
    internal static class Program
    {
        [STAThread]
        private static int Main(string[] args)
        {
            if (args.Length > 0)
            {
                try
                {
                    string directory = null;
                    var silent = false;
                    for (var i = 0; i < args.Length; i++)
                    {
                        if (args[i] == "--silent") silent = true;
                        else if (args[i] == "--installto" && i + 1 < args.Length) directory = args[++i];
                        else throw new ArgumentException("Usage: Kien-Setup.exe --silent --installto <folder>");
                    }
                    if (!silent || String.IsNullOrWhiteSpace(directory))
                        throw new ArgumentException("CLI installation requires --silent and --installto <folder>.");
                    SetupWindow.InstallFromCommandLine(directory);
                    return 0;
                }
                catch (Exception error) { Console.Error.WriteLine(error.Message); return 1; }
            }
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new SetupWindow());
            return 0;
        }
    }

    public sealed class SetupWindow : Form
    {
        private readonly TextBox _folder;
        private readonly Button _browse;
        private readonly Button _install;
        private readonly Button _cancel;
        private readonly Label _status;
        private readonly ProgressBar _progress;
        private readonly string _existing;
        private bool _installing;
        private bool _installed;

        public SetupWindow()
        {
            Text = "Kien Setup";
            ClientSize = new Size(640, 350);
            Font = new Font("Segoe UI", 10);
            AutoScaleDimensions = new SizeF(96, 96);
            AutoScaleMode = AutoScaleMode.Dpi;
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            MinimizeBox = false;
            StartPosition = FormStartPosition.CenterScreen;
            BackColor = Color.White;
            var title = new Label { Text = "Kien", Font = new Font("Segoe UI", 23, FontStyle.Bold),
                Location = new Point(28, 20), AutoSize = true };
            var subtitle = new Label { Text = "a floating notch for Windows", ForeColor = Color.DimGray,
                Location = new Point(30, 65), AutoSize = true };
            var prompt = new Label { Text = "Choose Install Location", Font = new Font("Segoe UI", 11, FontStyle.Bold),
                Location = new Point(30, 111), AutoSize = true };
            var help = new Label { Text = "Select the folder where you would like to install Kien.",
                Location = new Point(30, 143), AutoSize = true };
            _existing = FindExistingInstallation();
            _folder = new TextBox { Name = "InstallFolder", Location = new Point(32, 176), Size = new Size(465, 28),
                Text = _existing ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Kien") };
            _browse = new Button { Name = "BrowseFolder", Text = "Browse...", Location = new Point(507, 174), Size = new Size(100, 31) };
            _browse.Click += delegate { Browse(); };
            _status = new Label { Name = "InstallStatus", Text = "You can choose a folder on C:, D:, or another local drive.",
                Location = new Point(32, 217), Size = new Size(575, 46), ForeColor = Color.DimGray };
            _progress = new ProgressBar { Location = new Point(32, 265), Size = new Size(575, 8), Visible = false,
                Style = ProgressBarStyle.Marquee };
            var footer = new Panel { BackColor = Color.FromArgb(245, 245, 245), Dock = DockStyle.Bottom, Height = 58 };
            _install = new Button { Name = "Install", Text = "Install", Location = new Point(398, 13), Size = new Size(100, 32) };
            _cancel = new Button { Name = "Cancel", Text = "Cancel", Location = new Point(508, 13), Size = new Size(100, 32) };
            _install.Click += async delegate { await InstallAsync(); };
            _cancel.Click += delegate { Close(); };
            footer.Controls.AddRange(new Control[] { _install, _cancel });
            Controls.AddRange(new Control[] { title, subtitle, prompt, help, _folder, _browse, _status, _progress, footer });
            AcceptButton = _install;
            CancelButton = _cancel;
            if (_existing != null)
            {
                _folder.ReadOnly = true;
                _browse.Enabled = false;
                _install.Text = "Update";
                _status.Text = "Kien is already installed. Updates use its current folder. To change drives, uninstall the existing copy first.";
            }
            FormClosing += delegate(object sender, FormClosingEventArgs e) { if (_installing) e.Cancel = true; };
        }

        private void Browse()
        {
            using (var dialog = new FolderBrowserDialog())
            {
                dialog.Description = "Choose a location for Kien. A Kien folder will be added if needed.";
                if (Directory.Exists(_folder.Text)) dialog.SelectedPath = _folder.Text;
                dialog.ShowNewFolderButton = true;
                if (dialog.ShowDialog(this) != DialogResult.OK) return;
                var chosen = dialog.SelectedPath.TrimEnd('\\');
                _folder.Text = String.Equals(Path.GetFileName(chosen), "Kien", StringComparison.OrdinalIgnoreCase)
                    ? chosen : Path.Combine(chosen + "\\", "Kien");
            }
        }

        private async Task InstallAsync()
        {
            if (_installed)
            {
                try { Process.Start(new ProcessStartInfo(Path.Combine(_folder.Text, "current", "Kien.exe")) { UseShellExecute = true }); Close(); }
                catch (Exception error) { ShowError("Unable to launch Kien. " + error.Message); }
                return;
            }
            string path;
            try
            {
                path = InstallLocation.Validate(_folder.Text, _existing);
                InstallLocation.VerifyWritable(path);
                _folder.Text = path;
            }
            catch (Exception error) { ShowError(error.Message); return; }
            _installing = true;
            _folder.Enabled = _browse.Enabled = _install.Enabled = _cancel.Enabled = false;
            _progress.Visible = true;
            _status.Text = "Installing Kien...";
            try
            {
                await Task.Run(delegate { InstallPayload(path); });
                _installed = true;
                _status.Text = "Kien has been installed successfully. Future updates will use this folder.";
                _install.Text = "Launch Kien";
                _cancel.Text = "Close";
            }
            catch (Exception error)
            {
                _status.Text = "Installation did not complete. Please check the folder and try again.";
                ShowError(error.Message);
                _folder.Enabled = true;
                _browse.Enabled = _existing == null;
            }
            finally
            {
                _installing = false;
                _progress.Visible = false;
                _install.Enabled = _cancel.Enabled = true;
            }
        }

        public static void InstallFromCommandLine(string directory)
        {
            var path = InstallLocation.Validate(directory, FindExistingInstallation());
            InstallLocation.VerifyWritable(path);
            InstallPayload(path);
        }

        private static void InstallPayload(string path)
        {
            var temporary = Path.Combine(Path.GetTempPath(), "KienSetup-" + Guid.NewGuid().ToString("N"));
            var payload = Path.Combine(temporary, "Kien-Engine.exe");
            Directory.CreateDirectory(temporary);
            try
            {
                using (var input = Assembly.GetExecutingAssembly().GetManifestResourceStream("Kien.InstallerPayload"))
                using (var output = new FileStream(payload, FileMode.CreateNew, FileAccess.Write))
                {
                    if (input == null) throw new IOException("The installer package is incomplete. Please download it again.");
                    input.CopyTo(output);
                }
                using (var child = Process.Start(new ProcessStartInfo(payload, InstallLocation.EngineArguments(path))
                { UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = temporary }))
                {
                    child.WaitForExit();
                    if (child.ExitCode != 0) throw new IOException("Installation could not finish (code " + child.ExitCode + "). Please close Kien and try again.");
                }
                if (!File.Exists(Path.Combine(path, "current", "Kien.exe")) || !File.Exists(Path.Combine(path, "Update.exe")))
                    throw new IOException("The installation could not be verified in the selected folder.");
            }
            finally
            {
                // Only remove the exact generated payload and its now-empty directory.
                try { File.Delete(payload); Directory.Delete(temporary, false); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }

        private static string FindExistingInstallation()
        {
            foreach (var view in new[] { RegistryView.Registry64, RegistryView.Registry32 })
            {
                try
                {
                    using (var root = RegistryKey.OpenBaseKey(RegistryHive.CurrentUser, view))
                    using (var key = root.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Uninstall\Kien"))
                    {
                        var path = key == null ? null : key.GetValue("InstallLocation") as string;
                        if (!String.IsNullOrEmpty(path) && File.Exists(Path.Combine(path, "Update.exe")) &&
                            File.Exists(Path.Combine(path, "current", "Kien.exe"))) return path;
                    }
                }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
                catch (System.Security.SecurityException) { }
            }
            return null;
        }

        private void ShowError(string text) { MessageBox.Show(this, text, "Kien Setup", MessageBoxButtons.OK, MessageBoxIcon.Error); }
    }
}
