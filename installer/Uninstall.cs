using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows.Forms;

internal static class Uninstall
{
    private const string Caption = "Uninstall GameSave";

    [DllImport("msi.dll", CharSet = CharSet.Unicode)]
    private static extern int MsiQueryProductState(string product);

    [STAThread]
    private static void Main()
    {
        Application.EnableVisualStyles();
        if (MsiQueryProductState(InstallerIdentity.ProductCode) != 5)
        {
            MessageBox.Show("Windows Installer could not find GameSave for this account.",
                Caption, MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }

        var apps = Process.GetProcessesByName("GameSave");
        foreach (var app in apps) app.Dispose();
        if (apps.Length != 0)
        {
            MessageBox.Show("Quit GameSave from the system tray, then open this uninstaller again.",
                Caption, MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }

        var confirmation = MessageBox.Show(
            "Remove GameSave and its tracking settings from this Windows account? Your backup folders and original game saves will be kept.",
            Caption, MessageBoxButtons.YesNo, MessageBoxIcon.Question, MessageBoxDefaultButton.Button2);
        if (confirmation != DialogResult.Yes) return;

        try
        {
            var system = Environment.SystemDirectory;
            var start = new ProcessStartInfo(Path.Combine(system, "msiexec.exe"),
                "/x " + InstallerIdentity.ProductCode + " /qb /norestart")
            {
                UseShellExecute = false,
                WorkingDirectory = system
            };
            // Return immediately so Windows Installer can remove this executable as part of the product.
            using (Process.Start(start)) { }
        }
        catch (Win32Exception error)
        {
            MessageBox.Show("Windows Installer could not start. " + error.Message,
                Caption, MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
    }
}
