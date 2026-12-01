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

    internal sealed class Engine : IDisposable
    {
        private readonly string file;

        /// <summary>Path of holo.exe, for commands that keep their own process such as mount.</summary>
        internal string Executable { get { return file; } }
        private Process running;
        private bool cancelled;

        internal Engine(string file)
        {
            this.file = file;
        }

        internal Task<EngineReply> Run(params string[] args)
        {
            return RunTool(file, args);
        }

        /// <summary>Runs another executable under the same cancellation, such as the Windows tar.exe for .rar.</summary>
        internal async Task<EngineReply> RunTool(string executable, params string[] args)
        {
            if (running != null)
                throw new InvalidOperationException("O motor já está executando uma operação.");

            var start = new ProcessStartInfo(executable) {
                UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
                StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8,
                Arguments = string.Join(" ", Array.ConvertAll(args, Quote))
            };
            cancelled = false;
            using (var process = Process.Start(start))
            {
                running = process;
                try
                {
                    Task<string> stdout = process.StandardOutput.ReadToEndAsync();
                    Task<string> stderr = process.StandardError.ReadToEndAsync();
                    await Task.Run(() => process.WaitForExit());
                    await Task.WhenAll(stdout, stderr);
                    if (cancelled)
                        throw new OperationCanceledException();
                    return new EngineReply { ExitCode = process.ExitCode, Output = stdout.Result, Error = stderr.Result };
                }
                finally
                {
                    running = null;
                }
            }
        }

        internal async Task<string> Read(params string[] args)
        {
            EngineReply reply = await Run(args);
            if (reply.ExitCode != 0)
                throw new IOException(reply.Error.Trim(), reply.ExitCode);
            return reply.Output;
        }

        internal void Cancel()
        {
            if (running == null)
                return;
            cancelled = true;
            try { running.Kill(); }
            catch (InvalidOperationException) { }
            catch (System.ComponentModel.Win32Exception) { if (!running.HasExited) throw; }
        }

        public void Dispose() { Cancel(); }

        // Windows command-line quoting for the MSVC executable, including trailing backslashes.
        private static string Quote(string value)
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
