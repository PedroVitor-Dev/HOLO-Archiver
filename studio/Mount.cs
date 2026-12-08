using Microsoft.Win32;
using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;

namespace HoloStudio
{
    /// <summary>
    /// A .holo mounted read-only as a drive by "holo mount" through WinFsp. The drive lives as long as
    /// the holo process: Stop asks it to unmount, and the drive also disappears if the process ends.
    /// </summary>
    internal sealed class MountSession : IDisposable
    {
        internal const string WinFspPage = "https://winfsp.dev/rel/";
        private readonly Process process;
        internal readonly string Archive;
        internal readonly string Drive;

        /// <summary>Raised on the thread pool when the drive goes away without Stop.</summary>
        internal event Action Ended;

        private MountSession(Process process, string archive, string drive)
        {
            this.process = process;
            Archive = archive;
            Drive = drive;
            process.EnableRaisingEvents = true;
            process.Exited += (sender, args) => {
                Action ended = Ended;
                if (ended != null) ended();
            };
        }

        internal string Root { get { return Drive + "\\"; } }

        internal bool Running { get { return !process.HasExited; } }

        /// <summary>Whether the WinFsp driver and its DLL are installed on this machine.</summary>
        internal static bool WinFspInstalled
        {
            get {
                try {
                    using (RegistryKey key = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\WOW6432Node\WinFsp")) {
                        string folder = key == null ? null : key.GetValue("InstallDir") as string;
                        return folder != null && File.Exists(Path.Combine(folder, "bin", "winfsp-x64.dll"));
                    }
                } catch (System.Security.SecurityException) {
                    return false;
                } catch (IOException) {
                    return false;
                }
            }
        }

        internal static async Task<MountSession> Start(string holo, string archive)
        {
            var start = new ProcessStartInfo(holo) {
                UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true,
                StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8,
                Arguments = "mount \"" + archive + "\""
            };
            // The Studio reads the engine in English and translates it itself, so a HOLO_LANG set for the
            // terminal must not reach the engine it talks to.
            start.EnvironmentVariables.Remove("HOLO_LANG");
            Process process = Process.Start(start);
            Task<string> errors = process.StandardError.ReadToEndAsync();
            Task<string> line = process.StandardOutput.ReadLineAsync();
            Task first = await Task.WhenAny(line, Task.Delay(TimeSpan.FromSeconds(60)));
            Match match = first == line && line.Result != null
                ? Regex.Match(line.Result, @"^mounted\t([D-Z]:)$") : Match.Empty;
            if (!match.Success) {
                if (!process.HasExited) {
                    try { process.Kill(); } catch (InvalidOperationException) { }
                }
                await Task.WhenAny(errors, Task.Delay(2000));
                string detail = errors.IsCompleted ? errors.Result : "";
                throw new IOException(Explain(detail));
            }
            var session = new MountSession(process, archive, match.Groups[1].Value);
            // WinFsp reports the volume before Windows lists the drive; wait for it to answer.
            for (int i = 0; i < 100 && !Directory.Exists(session.Root) && session.Running; i++)
                await Task.Delay(100);
            if (!Directory.Exists(session.Root)) {
                session.Stop();
                throw new IOException(L.F("O Windows não mostrou a unidade {0}. Tente montar de novo.", session.Drive));
            }
            return session;
        }

        private static string Explain(string detail)
        {
            string raw = (detail ?? "").Replace("The service holo has been started.", "").Trim();
            string text = raw.Length == 0 ? "" : Studio.Clean(raw);
            if (raw.IndexOf("WinFsp is not installed", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.F("O WinFsp não está instalado. Instale-o em {0} para montar arquivos como unidade.", WinFspPage);
            if (raw.IndexOf("no free drive letter", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("Não há letra de unidade livre para montar o arquivo. Desmonte outra unidade e tente de novo.");
            return text.Length == 0 ? L.T("O HOLO não conseguiu montar o arquivo como unidade.") : text;
        }

        /// <summary>Unmounts and waits for the holo process; never throws.</summary>
        internal void Stop()
        {
            try {
                if (process.HasExited)
                    return;
                process.StandardInput.WriteLine("unmount");
                process.StandardInput.Close();
                if (!process.WaitForExit(10000))
                    process.Kill();
            } catch (IOException) {
            } catch (InvalidOperationException) {
            } catch (System.ComponentModel.Win32Exception) {
            }
        }

        public void Dispose()
        {
            Stop();
            process.Dispose();
        }
    }
}
