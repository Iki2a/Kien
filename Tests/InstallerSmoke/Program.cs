using System;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Windows.Forms;

internal static class InstallerSmoke
{
    [STAThread]
    private static int Main(string[] args)
    {
        InstallerLocationTests.Run();
        Application.EnableVisualStyles();
        var assembly = Assembly.LoadFrom(Path.GetFullPath(args[0]));
        var formType = assembly.GetType("Kien.Installer.SetupWindow");
        var testRoot = Path.GetFullPath(args[1]);
        Environment.SetEnvironmentVariable("KIEN_INSTALLER_TEST_ROOT", testRoot);
        using (var form = (Form)Activator.CreateInstance(formType))
        {
            var folder = (TextBox)form.Controls.Find("InstallFolder", true)[0];
            var browse = (Button)form.Controls.Find("BrowseFolder", true)[0];
            if (browse.Text != "Browse...") throw new Exception("Folder picker button missing");
            var target = Path.Combine(testRoot, "Drive choice with spaces", "Kien");
            folder.Text = target;
            form.ShowInTaskbar = false;
            form.StartPosition = FormStartPosition.Manual;
            form.Location = new Point(-10000, -10000);
            form.Show();
            Application.DoEvents();
            var handle = form.Handle;
            form.PerformLayout();
            using (var picture = new Bitmap(form.Width, form.Height))
            {
                form.DrawToBitmap(picture, new Rectangle(Point.Empty, picture.Size));
                picture.Save(args[2], System.Drawing.Imaging.ImageFormat.Png);
            }
            form.Hide();
            Console.WriteLine("PASS installer renders folder entry and Browse button");
            var install = formType.GetMethod("InstallPayload", BindingFlags.Static | BindingFlags.NonPublic);
            install.Invoke(null, new object[] { target });
            if (File.ReadAllText(Path.Combine(target, "received-location.txt")) != target)
                throw new Exception("Selected destination changed before reaching install engine");
            Console.WriteLine("PASS embedded engine receives the exact chosen folder, including spaces");
            Environment.SetEnvironmentVariable("KIEN_INSTALLER_TEST_FAIL", "1");
            try { install.Invoke(null, new object[] { target }); throw new Exception("Engine failure reported success"); }
            catch (TargetInvocationException error)
            {
                if (!(error.InnerException is IOException)) throw;
                Console.WriteLine("PASS failed installation is not reported as success");
            }
            Environment.SetEnvironmentVariable("KIEN_INSTALLER_TEST_FAIL", null);
            var code = (int)assembly.EntryPoint.Invoke(null, new object[] { new[] { "--silent", "--installto", target } });
            if (code != 0) throw new Exception("CLI installation failed");
            var invalidCode = (int)assembly.EntryPoint.Invoke(null, new object[] { new[] { "--silent", "--installto", Path.GetPathRoot(target) } });
            if (invalidCode == 0) throw new Exception("CLI accepted a drive root");
            Console.WriteLine("PASS CLI installation uses the same destination validation and engine");
        }
        return 0;
    }
}
