using System;
using System.Diagnostics;
using System.IO;
using System.Drawing;
using System.Text.RegularExpressions;
using System.Reflection;
using System.Windows.Forms;

internal static class CypherSetup
{
    // Keep the setup executable compatible with the .NET Framework compiler
    // available on Windows without installing a separate runtime.
    private sealed class Choices
    {
        public bool Viewer = true;
        public bool Mcp = true;
        public bool Register = true;
        public string Origin;
        public string CodexHome;

        public bool ReadTestOptions(string[] args)
        {
            Register = false;
            for (int i = 2; i < args.Length; i++) {
                switch (args[i]) {
                    case "--without-mcp": Mcp = false; break;
                    case "--connect-only": Viewer = false; break;
                    case "--remote-origin":
                        if (++i == args.Length || !ValidOrigin(args[i])) return false;
                        Origin = args[i];
                        break;
                    case "--codex-home":
                        if (++i == args.Length || String.IsNullOrWhiteSpace(args[i])) return false;
                        CodexHome = args[i];
                        Register = true;
                        break;
                    default: return false;
                }
            }
            return Viewer || Origin != null;
        }
    }

    // Only a plain origin can be passed to the installer. The script repeats
    // this validation for operators who install directly from a payload.
    private static bool ValidOrigin(string value)
    {
        Match parts = Regex.Match(value, @"\A(?i:https)://([A-Za-z0-9.-]+|\[[0-9a-fA-F:]+\])(?::[1-9][0-9]{0,4})?/?\z");
        string host = parts.Groups[1].Value;
        Uri url;
        if (!parts.Success || host.Length > 253 || !Uri.TryCreate(value, UriKind.Absolute, out url)
            || url.Port == 0) return false;
        if (url.HostNameType == UriHostNameType.IPv6) return true;
        if (!String.Equals(host, url.Host, StringComparison.OrdinalIgnoreCase)) return false;
        if (Regex.IsMatch(host, "^[0-9.]+$")) return url.HostNameType == UriHostNameType.IPv4;
        foreach (string label in host.Split('.')) {
            if (!Regex.IsMatch(label, "^[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?$")) return false;
        }
        return true;
    }

    private static string ExistingOrigin(string location)
    {
        // Read only our two-line shortcut. Other Internet Shortcut fields are
        // never forwarded to setup or to a browser.
        try {
            var file = new FileInfo(Path.Combine(location, "Cypher Connect.url"));
            if (file.Exists && file.Length <= 1024 && (file.Attributes & FileAttributes.ReparsePoint) == 0) {
                string[] lines = File.ReadAllLines(file.FullName);
                if (lines.Length == 2 && lines[0] == "[InternetShortcut]" && lines[1].StartsWith("URL=", StringComparison.Ordinal)) {
                    string value = lines[1].Substring(4);
                    if (ValidOrigin(value)) return value;
                }
            }
        } catch (IOException) { } catch (UnauthorizedAccessException) { }
        return null;
    }

    private static bool SelectComponents(Choices selected)
    {
        string location = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "Cypher");
        bool existing = File.Exists(Path.Combine(location, "cypher-viewer.exe"));
        bool hasMcp = File.Exists(Path.Combine(location, "cypher-mcp.exe"));
        string previous = ExistingOrigin(location);
        Application.EnableVisualStyles();
        using (var dialog = new Form {
            Text = "Cypher Setup", StartPosition = FormStartPosition.CenterScreen,
            FormBorderStyle = FormBorderStyle.FixedDialog, MaximizeBox = false, MinimizeBox = false,
            AutoScaleMode = AutoScaleMode.Font, AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink,
            Font = SystemFonts.MessageBoxFont, Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath)
        }) {
            var column = new FlowLayoutPanel {
                AutoSize = true, WrapContents = false, FlowDirection = FlowDirection.TopDown,
                Padding = new Padding(22), Dock = DockStyle.Fill
            };
            dialog.Controls.Add(column);
            var title = new Label { Text = "Choose Cypher components", AutoSize = true,
                Font = new Font(dialog.Font.FontFamily, 15, FontStyle.Bold), Margin = new Padding(3, 0, 3, 14) };
            var desktop = new CheckBox { Text = existing ? "Update Cypher Viewer on this PC" : "Install Cypher Viewer on this PC",
                Checked = existing || previous == null, AutoSize = true };
            var mcp = new CheckBox { Text = "Include local AI tools (MCP) and LSL and Lua compilers",
                Checked = !existing || hasMcp, AutoSize = true, Margin = new Padding(24, 6, 3, 3) };
            var register = new CheckBox { Text = "Register Cypher with Codex", AutoSize = true,
                Checked = !existing, Margin = new Padding(45, 6, 3, 3) };
            var remote = new CheckBox { Text = previous == null ? "Add a Cypher Connect shortcut" : "Update the Cypher Connect shortcut",
                Checked = previous != null && !existing, AutoSize = true, Margin = new Padding(3, 17, 3, 3) };
            var prompt = new Label { Text = "Open an existing Cypher Web host in your browser.", AutoSize = true, Margin = new Padding(24, 4, 3, 3) };
            var origin = new TextBox { Width = 380, Text = previous ?? "https://", MaxLength = 270, AccessibleName = "Cypher Web HTTPS address", Margin = new Padding(24, 6, 3, 3) };
            var note = new Label { AutoSize = true, MaximumSize = new Size(410, 0), Margin = new Padding(3, 12, 3, 12) };
            var buttons = new FlowLayoutPanel { AutoSize = true, FlowDirection = FlowDirection.RightToLeft, Anchor = AnchorStyles.Right };
            var install = new Button { Text = "Install", AutoSize = true, Padding = new Padding(8, 3, 8, 3), DialogResult = DialogResult.OK };
            var cancel = new Button { Text = "Cancel", AutoSize = true, Padding = install.Padding, DialogResult = DialogResult.Cancel };
            if (!SystemInformation.HighContrast) {
                // Match the Windows setup palette to Cypher Web's panel and accent.
                dialog.BackColor = ColorTranslator.FromHtml("#202a24");
                dialog.ForeColor = Color.White;
                title.ForeColor = ColorTranslator.FromHtml("#86f5a7");
                install.UseVisualStyleBackColor = cancel.UseVisualStyleBackColor = false;
                install.FlatStyle = cancel.FlatStyle = FlatStyle.Flat;
                install.BackColor = ColorTranslator.FromHtml("#32c96a");
                install.ForeColor = Color.Black;
                cancel.BackColor = dialog.BackColor;
            }
            buttons.Controls.AddRange(new Control[] { install, cancel });
            column.Controls.AddRange(new Control[] { title, desktop, mcp, register, remote, prompt, origin, note, buttons });
            dialog.AcceptButton = install;
            dialog.CancelButton = cancel;
            EventHandler update = delegate {
                mcp.Enabled = desktop.Checked;
                register.Enabled = desktop.Checked && mcp.Checked;
                origin.Enabled = remote.Checked;
                bool valid = !remote.Checked || ValidOrigin(origin.Text);
                install.Enabled = (desktop.Checked || remote.Checked) && valid;
                note.Text = !valid ? "Enter the HTTPS root, for example https://cypher.home.arpa:8443/"
                    : !desktop.Checked && !remote.Checked ? "Select Viewer or Connect to continue."
                    : !desktop.Checked ? "Connect leaves any existing viewer and MCP installation unchanged."
                    : existing && hasMcp && !mcp.Checked ? "This removes the local MCP tools. Existing Codex entries will remain unchanged."
                    : mcp.Checked ? "The Viewer shortcut will enable local assistant access."
                    : "The Viewer shortcut will use your saved privacy settings.";
            };
            foreach (var check in new CheckBox[] { desktop, mcp, remote }) check.CheckedChanged += update;
            origin.TextChanged += update;
            update(null, EventArgs.Empty);
            if (dialog.ShowDialog() != DialogResult.OK) return false;
            selected.Viewer = desktop.Checked;
            selected.Mcp = mcp.Checked && desktop.Checked;
            selected.Register = register.Checked && selected.Mcp;
            selected.Origin = remote.Checked ? origin.Text : null;
            return true;
        }
    }

    [STAThread]
    private static int Main(string[] args)
    {
        var selected = new Choices();
        bool test = args.Length >= 2 && args[0] == "--test-install";
        if (test) {
            if (!selected.ReadTestOptions(args)) return 2;
        } else {
            if (args.Length != 0) return 2;
            if (!SelectComponents(selected)) return 1;
        }

        string root = Path.Combine(Path.GetTempPath(), "CypherSetup-" + Guid.NewGuid().ToString("N"));
        string report = test ? Path.GetFullPath(args[1]) + ".log" : null;
        try
        {
            Directory.CreateDirectory(root);
            string payload = Path.Combine(root, "Cypher-payload.zip");
            string script = Path.Combine(root, "install-cypher.ps1");
            if (selected.Viewer) Extract("Cypher.payload.zip", payload);
            Extract("Cypher.install.ps1", script);
            string arguments = "-NoProfile -ExecutionPolicy Bypass -File " + Quote(script) + " -Payload " + Quote(payload);
            if (test) {
                arguments += " -InstallDir " + Quote(Path.GetFullPath(args[1])) + " -NoShortcuts -NoLaunch";
            }
            if (!selected.Viewer) arguments += " -ConnectOnly";
            if (!selected.Mcp) arguments += " -WithoutMcp";
            if (selected.Origin != null) arguments += " -RemoteOrigin " + Quote(selected.Origin);
            if (!selected.Register) arguments += " -SkipCodexRegistration";
            else if (test) arguments += " -CodexHome " + Quote(Path.GetFullPath(selected.CodexHome));
            var start = new ProcessStartInfo("powershell.exe", arguments) {
                UseShellExecute = false,
                CreateNoWindow = test,
                RedirectStandardOutput = test,
                RedirectStandardError = test,
                WorkingDirectory = root
            };
            using (Process process = Process.Start(start))
            {
                if (process == null) throw new InvalidOperationException("Could not start installation.");
                if (test) {
                    var standard = process.StandardOutput.ReadToEndAsync();
                    var errors = process.StandardError.ReadToEndAsync();
                    process.WaitForExit();
                    File.WriteAllText(report, standard.Result + errors.Result);
                } else {
                    process.WaitForExit();
                }
                if (process.ExitCode != 0) throw new InvalidOperationException("Installation returned exit code " + process.ExitCode + ".");
            }
            if (!test) MessageBox.Show("Your selected components are installed.", "Cypher Setup", MessageBoxButtons.OK, MessageBoxIcon.Information);
            return 0;
        }
        catch (Exception error)
        {
            if (test) File.AppendAllText(report, error.ToString() + Environment.NewLine);
            else MessageBox.Show(error.Message, "Cypher installation failed", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
        finally
        {
            try {
                string resolved = Path.GetFullPath(root);
                if (Directory.Exists(resolved) && Path.GetFileName(resolved).StartsWith("CypherSetup-", StringComparison.Ordinal)
                    && string.Equals(Path.GetDirectoryName(resolved), Path.GetFullPath(Path.GetTempPath()).TrimEnd(Path.DirectorySeparatorChar), StringComparison.OrdinalIgnoreCase))
                    Directory.Delete(resolved, true);
            } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }
    }

    private static void Extract(string resource, string path)
    {
        using (Stream input = Assembly.GetExecutingAssembly().GetManifestResourceStream(resource))
        {
            if (input == null) throw new InvalidOperationException("Installer payload is incomplete.");
            using (var output = File.Create(path)) input.CopyTo(output);
        }
    }

    private static string Quote(string path)
    {
        return "\"" + path.TrimEnd(Path.DirectorySeparatorChar) + "\"";
    }
}
