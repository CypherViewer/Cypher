using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Windows.Forms;

internal static class CypherSetup
{
    [STAThread]
    private static int Main(string[] args)
    {
        bool test = (args.Length == 2 || (args.Length == 4 && args[2] == "--codex-home")) && args[0] == "--test-install";
        if (args.Length != 0 && !test) return 2;
        if (!test && MessageBox.Show("Install Cypher Viewer and its local MCP sidecar?", "Cypher Viewer Setup",
                MessageBoxButtons.OKCancel, MessageBoxIcon.Question) != DialogResult.OK) return 1;

        string root = Path.Combine(Path.GetTempPath(), "CypherSetup-" + Guid.NewGuid().ToString("N"));
        string report = test ? Path.GetFullPath(args[1]) + ".log" : null;
        try
        {
            Directory.CreateDirectory(root);
            string payload = Path.Combine(root, "Cypher-payload.zip");
            string script = Path.Combine(root, "install-cypher.ps1");
            Extract("Cypher.payload.zip", payload);
            Extract("Cypher.install.ps1", script);
            string arguments = "-NoProfile -ExecutionPolicy Bypass -File " + Quote(script) + " -Payload " + Quote(payload);
            if (test) {
                arguments += " -InstallDir " + Quote(Path.GetFullPath(args[1])) + " -NoShortcuts -NoLaunch";
                if (args.Length == 4) arguments += " -CodexHome " + Quote(Path.GetFullPath(args[3]));
                else arguments += " -SkipCodexRegistration";
            }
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
            if (!test) MessageBox.Show("Cypher Viewer is installed.", "Cypher Viewer Setup", MessageBoxButtons.OK, MessageBoxIcon.Information);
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
