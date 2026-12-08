using System;
using System.Diagnostics;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;

namespace HoloStudio
{
    internal sealed class EngineReply
    {
        internal int ExitCode;
        internal string Output;
        internal string Error;
    }

    /// <summary>
    /// A progress line the engine writes with HOLO_PROGRESS: bytes and files done and expected. A total of
    /// zero is unknown. HOLO archives count restored bytes; other formats count archive bytes read.
    /// </summary>
    internal sealed class EngineProgress
    {
        internal ulong DoneBytes, TotalBytes, DoneFiles, TotalFiles;

        internal static EngineProgress Parse(string line)
        {
            string[] fields = line.Split('\t');
            if (fields.Length != 5 || fields[0] != "progress")
                return null;
            var values = new ulong[4];
            for (int i = 0; i < 4; i++)
                if (!ulong.TryParse(fields[i + 1], System.Globalization.NumberStyles.None,
                    System.Globalization.CultureInfo.InvariantCulture, out values[i]))
                    return null;
            return new EngineProgress { DoneBytes = values[0], TotalBytes = values[1], DoneFiles = values[2], TotalFiles = values[3] };
        }
    }

    internal sealed class Engine : IDisposable
    {
        private readonly string file;

        /// <summary>Path of holo.exe, for commands that keep their own process such as mount.</summary>
        internal string Executable { get { return file; } }
        private Process running;
        private bool cancelled;
        private bool cancelOnInputClose;

        internal Engine(string file)
        {
            this.file = file;
        }

        internal Task<EngineReply> Run(params string[] args)
        {
            return RunTool(file, null, null, args);
        }

        /// <summary>Runs the engine with progress reports; a null progress runs it like the plain overload.</summary>
        internal Task<EngineReply> Run(IProgress<EngineProgress> progress, params string[] args)
        {
            return RunTool(file, progress, null, args);
        }

        /// <summary>Runs another executable under the same cancellation, such as the Windows tar.exe for .rar.</summary>
        internal Task<EngineReply> RunTool(string executable, params string[] args)
        {
            return RunTool(executable, null, null, args);
        }

        /// <summary>Streams selected stdout lines and closes stdin to request cooperative cancellation.</summary>
        internal Task<EngineReply> RunObserved(Func<string, bool> consumeLine, params string[] args)
        {
            return RunTool(file, null, consumeLine, args);
        }

        private async Task<EngineReply> RunTool(string executable, IProgress<EngineProgress> progress, Func<string, bool> consumeLine, string[] args)
        {
            if (running != null)
                throw new InvalidOperationException(L.T("O motor já está executando uma operação."));

            var start = new ProcessStartInfo(executable) {
                UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
                RedirectStandardInput = consumeLine != null,
                StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8,
                Arguments = string.Join(" ", Array.ConvertAll(args, Quote))
            };
            // Progress lines only when someone listens, so they never mix with error messages.
            if (progress != null) start.EnvironmentVariables["HOLO_PROGRESS"] = "1";
            else start.EnvironmentVariables.Remove("HOLO_PROGRESS");
            // The Studio reads the engine in English and translates it itself, so a HOLO_LANG set for the
            // terminal must not reach the engine it talks to.
            start.EnvironmentVariables.Remove("HOLO_LANG");
            cancelled = false;
            using (var process = Process.Start(start))
            {
                running = process;
                cancelOnInputClose = consumeLine != null;
                try
                {
                    Task<string> stdout = consumeLine == null ? process.StandardOutput.ReadToEndAsync()
                        : ReadObserved(process.StandardOutput, consumeLine);
                    Task<string> stderr = progress == null ? process.StandardError.ReadToEndAsync()
                        : ReadErrors(process.StandardError, progress);
                    await Task.Run(() => process.WaitForExit());
                    await Task.WhenAll(stdout, stderr);
                    if (cancelled && (!cancelOnInputClose || process.ExitCode != 0))
                        throw new OperationCanceledException();
                    return new EngineReply { ExitCode = process.ExitCode, Output = stdout.Result, Error = stderr.Result };
                }
                finally
                {
                    running = null;
                    cancelOnInputClose = false;
                }
            }
        }

        internal Task<string> Read(params string[] args)
        {
            return Read(null, args);
        }

        internal async Task<string> Read(IProgress<EngineProgress> progress, params string[] args)
        {
            EngineReply reply = await Run(progress, args);
            if (reply.ExitCode != 0)
                throw new IOException(reply.Error.Trim(), reply.ExitCode);
            return reply.Output;
        }

        /// <summary>Forwards progress lines as they arrive and keeps every other line as the error text.</summary>
        private static async Task<string> ReadErrors(StreamReader reader, IProgress<EngineProgress> progress)
        {
            var text = new StringBuilder();
            string line;
            while ((line = await reader.ReadLineAsync()) != null) {
                EngineProgress report = EngineProgress.Parse(line);
                if (report != null) progress.Report(report);
                else text.AppendLine(line);
            }
            return text.ToString();
        }

        private static async Task<string> ReadObserved(StreamReader reader, Func<string, bool> consumeLine)
        {
            var text = new StringBuilder();
            string line;
            while ((line = await reader.ReadLineAsync()) != null)
                if (!consumeLine(line)) text.AppendLine(line);
            return text.ToString();
        }

        internal void Cancel()
        {
            if (running == null || cancelled)
                return;
            cancelled = true;
            if (cancelOnInputClose) {
                running.StandardInput.Close();
                return;
            }
            try { running.Kill(); }
            catch (InvalidOperationException) { }
            catch (System.ComponentModel.Win32Exception) { if (!running.HasExited) throw; }
        }

        public void Dispose() { Cancel(); }

        // Windows command-line quoting for the MSVC executable, including trailing backslashes.
        internal static string Quote(string value)
        {
            string escaped = Regex.Replace(value, @"(\\*)(\""|$)", match => {
                string tail = match.Groups[2].Value;
                int extra = tail.Length;
                return new string('\\', 2 * match.Groups[1].Length + extra) + tail;
            });
            return "\"" + escaped + "\"";
        }
    }
}
