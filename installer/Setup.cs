using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.Win32;

internal sealed class Setup : Form
{
    private enum Step { Terms, Destination, Installing, Finished }

    private readonly Label heading = new Label();
    private readonly Label description = new Label();
    private readonly Panel content = new Panel();
    private readonly Button back = new Button();
    private readonly Button next = new Button();
    private readonly Button cancel = new Button();
    private readonly CheckBox accept = new CheckBox();
    private readonly TextBox destination = new TextBox();
    private readonly CheckBox launch = new CheckBox();
    private readonly Label errorLabel = new Label();
    private readonly bool updating;
    private Step step;
    private string installPath;

    [DllImport("msi.dll", CharSet = CharSet.Unicode)]
    private static extern int MsiQueryProductState(string product);

    [STAThread]
    private static void Main()
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new Setup());
    }

    private Setup()
    {
        updating = MsiQueryProductState(InstallerIdentity.ProductCode) == 5;
        string defaultPath = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "GameSave");
        installPath = updating ? ReadInstalledFolder() ?? defaultPath : defaultPath;

        Text = "GameSave Setup";
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(640, 440);
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = false;
        MinimizeBox = false;
        AutoScaleMode = AutoScaleMode.Dpi;
        Font = new Font("Segoe UI", 10);
        BackColor = SystemColors.Control;

        var layout = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 1, RowCount = 3, Margin = new Padding(0) };
        layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 96));
        layout.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        layout.RowStyles.Add(new RowStyle(SizeType.Absolute, 58));
        Controls.Add(layout);

        var header = new TableLayoutPanel {
            Dock = DockStyle.Fill, ColumnCount = 2, RowCount = 2, Margin = new Padding(0),
            BackColor = SystemColors.Window, Padding = new Padding(22, 13, 18, 8)
        };
        header.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        header.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 50));
        heading.Dock = DockStyle.Fill;
        heading.Font = new Font(Font.FontFamily, 17, FontStyle.Bold);
        heading.TextAlign = ContentAlignment.BottomLeft;
        description.Dock = DockStyle.Fill;
        description.TextAlign = ContentAlignment.MiddleLeft;
        var mark = new PictureBox { Image = Icon.ToBitmap(), Dock = DockStyle.Fill, SizeMode = PictureBoxSizeMode.CenterImage };
        header.Controls.Add(heading, 0, 0);
        header.Controls.Add(description, 0, 1);
        header.Controls.Add(mark, 1, 0);
        header.SetRowSpan(mark, 2);
        layout.Controls.Add(header, 0, 0);

        content.Dock = DockStyle.Fill;
        content.Margin = new Padding(22, 14, 22, 8);
        layout.Controls.Add(content, 0, 1);

        var buttons = new FlowLayoutPanel {
            Dock = DockStyle.Fill, FlowDirection = FlowDirection.RightToLeft,
            Padding = new Padding(12, 7, 12, 7), Margin = new Padding(0)
        };
        foreach (var button in new[] { cancel, next, back })
        {
            button.Size = new Size(96, 32);
            buttons.Controls.Add(button);
        }
        cancel.Text = "Cancel";
        back.Text = "< Back";
        cancel.Click += (sender, args) => Close();
        back.Click += (sender, args) => {
            installPath = destination.Text;
            ShowTerms();
        };
        next.Click += async (sender, args) => await Advance();
        layout.Controls.Add(buttons, 0, 2);
        AcceptButton = next;
        CancelButton = cancel;
        FormClosing += (sender, args) => args.Cancel = step == Step.Installing;

        accept.Text = "I accept the terms";
        accept.AutoSize = true;
        accept.Dock = DockStyle.Bottom;
        accept.Height = 35;
        accept.CheckedChanged += (sender, args) => next.Enabled = accept.Checked;
        destination.AccessibleName = "Installation folder";
        destination.ReadOnly = updating;
        launch.Text = "Launch GameSave";
        launch.AutoSize = true;
        launch.Checked = true;
        errorLabel.ForeColor = Color.Firebrick;
        errorLabel.Dock = DockStyle.Fill;

        ShowTerms();
    }

    private void ShowTerms()
    {
        step = Step.Terms;
        heading.Text = "License terms";
        description.Text = "Read and accept the terms to continue with GameSave Setup.";
        var terms = new TextBox {
            AccessibleName = "GameSave terms of use", Multiline = true, ReadOnly = true,
            Dock = DockStyle.Fill, BackColor = SystemColors.Window, ScrollBars = ScrollBars.Vertical
        };
        using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("Terms.txt"))
        using (var reader = new StreamReader(stream))
            terms.Text = reader.ReadToEnd().Replace("\r\n", "\n").Replace("\n", "\r\n");
        SetContent(terms, accept);
        back.Enabled = false;
        next.Enabled = accept.Checked;
        next.Text = "Next >";
    }

    private void ShowDestination(string error = "")
    {
        step = Step.Destination;
        heading.Text = updating ? "Update GameSave" : "Choose installation folder";
        description.Text = updating ? "The update will use your existing installation folder." : "Choose where to install GameSave on this PC.";
        var grid = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 2, RowCount = 4 };
        grid.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        grid.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 100));
        grid.RowStyles.Add(new RowStyle(SizeType.Absolute, 30));
        grid.RowStyles.Add(new RowStyle(SizeType.Absolute, 42));
        grid.RowStyles.Add(new RowStyle(SizeType.Absolute, 50));
        grid.RowStyles.Add(new RowStyle(SizeType.Percent, 100));
        var label = new Label { Text = "Installation folder", AutoSize = true };
        destination.Dock = DockStyle.Fill;
        destination.Text = installPath;
        var browse = new Button { Text = "Browse...", Dock = DockStyle.Fill, Enabled = !updating };
        browse.Click += (sender, args) => Browse();
        var hint = new Label {
            Dock = DockStyle.Fill,
            Text = "This folder holds the application. GameSave manages your backup folder separately."
        };
        grid.Controls.Add(label, 0, 0);
        grid.Controls.Add(destination, 0, 1);
        grid.Controls.Add(browse, 1, 1);
        grid.Controls.Add(hint, 0, 2);
        grid.SetColumnSpan(hint, 2);
        errorLabel.Text = error;
        grid.Controls.Add(errorLabel, 0, 3);
        grid.SetColumnSpan(errorLabel, 2);
        SetContent(grid);
        back.Enabled = true;
        next.Enabled = true;
        cancel.Enabled = true;
        next.Text = updating ? "Update" : "Install";
    }

    private void Browse()
    {
        using (var picker = new FolderBrowserDialog {
            Description = "Choose the folder where GameSave will be installed.",
            SelectedPath = ExistingAncestor(destination.Text),
            ShowNewFolderButton = true
        })
        {
            if (picker.ShowDialog(this) == DialogResult.OK) destination.Text = picker.SelectedPath;
        }
    }

    private static string ExistingAncestor(string path)
    {
        try
        {
            if (path.Length < 3 || path[1] != ':' || path[2] != '\\') return "";
            var folder = new DirectoryInfo(path);
            while (folder != null && !folder.Exists) folder = folder.Parent;
            return folder == null ? "" : folder.FullName;
        }
        catch (ArgumentException) { return ""; }
        catch (IOException) { return ""; }
        catch (NotSupportedException) { return ""; }
    }

    private void SetContent(params Control[] controls)
    {
        if (destination.Parent != null && destination.Parent.Parent == content) destination.Parent = null;
        if (errorLabel.Parent != null && errorLabel.Parent.Parent == content) errorLabel.Parent = null;
        var previousControls = new Control[content.Controls.Count];
        content.Controls.CopyTo(previousControls, 0);
        foreach (Control previous in previousControls)
        {
            content.Controls.Remove(previous);
            if (previous != accept && previous != launch) previous.Dispose();
        }
        content.Controls.AddRange(controls);
    }

    private async Task Advance()
    {
        if (step == Step.Terms)
        {
            if (accept.Checked) ShowDestination();
            return;
        }
        if (step == Step.Finished)
        {
            if (launch.Checked && launch.Enabled)
            {
                try
                {
                    Process.Start(new ProcessStartInfo(Path.Combine(installPath, "GameSave.exe")) {
                        WorkingDirectory = installPath, UseShellExecute = true
                    });
                }
                catch (Exception error)
                {
                    MessageBox.Show(this, "GameSave could not open. " + error.Message, Text);
                    return;
                }
            }
            Close();
            return;
        }
        if (step != Step.Destination) return;

        try
        {
            installPath = ValidateDestination(destination.Text, updating);
        }
        catch (Exception error)
        {
            errorLabel.Text = error.Message;
            return;
        }
        if (updating && GameSaveIsRunning())
        {
            errorLabel.Text = "Quit GameSave from the system tray, then try again.";
            return;
        }

        step = Step.Installing;
        heading.Text = updating ? "Updating GameSave" : "Installing GameSave";
        description.Text = "Windows Installer is copying and registering the application.";
        back.Enabled = next.Enabled = cancel.Enabled = false;
        SetContent(new ProgressBar { Dock = DockStyle.Top, Style = ProgressBarStyle.Marquee, Height = 19 });

        try
        {
            int code = await Task.Run(() => RunInstaller(installPath, updating));
            if (code == 0 || code == 3010)
            {
                EnsureDefaultBackupFolder();
                ShowFinished(code == 3010);
                return;
            }
            ShowDestination(code == 1618 ? "Another installation is running. Wait for it to finish, then try again." :
                "Windows Installer returned error " + code + ". See GameSave-Setup.log in your temporary folder.");
        }
        catch (Exception error)
        {
            ShowDestination("Setup could not finish. " + error.Message);
        }
    }

    private void ShowFinished(bool restart)
    {
        step = Step.Finished;
        heading.Text = updating ? "GameSave was updated" : "GameSave is installed";
        description.Text = restart ? "Restart Windows to finish setup." : "Click Finish to close GameSave Setup.";
        launch.Enabled = !restart;
        launch.Checked = !restart;
        launch.Dock = DockStyle.Bottom;
        SetContent(new Label { Text = installPath, Dock = DockStyle.Top, AutoEllipsis = true }, launch);
        next.Enabled = true;
        next.Text = "Finish";
        cancel.Visible = false;
    }

    private static string ValidateDestination(string value, bool existing)
    {
        value = value.Trim();
        if (value.Length < 3 || !char.IsLetter(value[0]) || value[1] != ':' ||
            (value[2] != '\\' && value[2] != '/') || value.IndexOf('"') >= 0)
            throw new ArgumentException("Enter a full folder path on a local drive, such as D:\\Apps\\GameSave.");

        string path = Path.GetFullPath(value).TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        if (path.Length < 3) throw new ArgumentException("Choose a folder inside the drive.");
        if (File.Exists(path)) throw new ArgumentException("That path points to a file. Choose a folder.");
        if (!existing && (File.Exists(Path.Combine(path, "GameSave.exe")) ||
                          File.Exists(Path.Combine(path, "Uninstall GameSave.exe"))))
            throw new ArgumentException("That folder already contains a GameSave executable. Choose another folder.");
        if (!Directory.Exists(Path.GetPathRoot(path))) throw new ArgumentException("The selected drive is unavailable.");
        return path;
    }

    private static string ReadInstalledFolder()
    {
        using (var key = Registry.CurrentUser.OpenSubKey(@"Software\GameSave\Installer"))
        {
            return key == null ? null : key.GetValue("InstallLocation") as string;
        }
    }

    private static void EnsureDefaultBackupFolder()
    {
        string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        if (File.Exists(Path.Combine(local, "dev.umarmahtab.gamesave", "settings.json"))) return;
        string documents = Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);
        foreach (var parent in new[] { documents, local })
        {
            if (string.IsNullOrEmpty(parent) || parent.StartsWith(@"\\")) continue;
            try
            {
                Directory.CreateDirectory(Path.Combine(parent, "GameSave Backups"));
                return;
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
    }

    private static bool GameSaveIsRunning()
    {
        var apps = Process.GetProcessesByName("GameSave");
        foreach (var app in apps) app.Dispose();
        return apps.Length > 0;
    }

    private static int RunInstaller(string path, bool updating)
    {
        string temp = Path.GetTempPath();
        string payload = Path.Combine(temp, "GameSave-" + Guid.NewGuid().ToString("N") + ".msi");
        try
        {
            using (var source = Assembly.GetExecutingAssembly().GetManifestResourceStream("GameSave.msi"))
            using (var destination = new FileStream(payload, FileMode.CreateNew, FileAccess.Write))
                source.CopyTo(destination);

            var executable = Path.Combine(Environment.SystemDirectory, "msiexec.exe");
            var log = Path.Combine(temp, "GameSave-Setup.log");
            var arguments = "/i \"" + payload + "\" /qn /norestart /l*v \"" + log + "\" INSTALLDIR=\"" + path +
                "\" ARPINSTALLLOCATION=\"" + path + "\"";
            if (updating) arguments += " REINSTALL=ALL REINSTALLMODE=vamus";
            using (var process = Process.Start(new ProcessStartInfo(executable, arguments) {
                UseShellExecute = false, CreateNoWindow = true
            }))
            {
                process.WaitForExit();
                return process.ExitCode;
            }
        }
        finally
        {
            try { File.Delete(payload); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
    }
}
