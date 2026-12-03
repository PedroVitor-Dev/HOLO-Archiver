using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Pipes;
using System.Text;
using System.Threading;

namespace HoloStudio
{
    /// <summary>
    /// The Explorer starts one process per selected item. The first "Compactar com HOLO" process collects the
    /// paths of the others through a local pipe, so a selection becomes one archive; the others exit at once.
    /// </summary>
    internal static class Selection
    {
        private static string Name(string command)
        {
            return "HOLO-Studio" + command + "-" + Process.GetCurrentProcess().SessionId.ToString();
        }

        /// <summary>All paths of the selection, or null when another process takes this one.</summary>
        internal static List<string> Gather(string path, string command)
        {
            string name = Name(command);
            bool leader;
            using (var mutex = new Mutex(true, @"Local\" + name, out leader)) {
                if (!leader)
                    return Handover(name, path) ? null : new List<string> { path };
                var paths = new List<string> { path };
                // Explorer starts the processes almost together; wait a little longer for the first one.
                TimeSpan wait = TimeSpan.FromMilliseconds(1000);
                var limit = Stopwatch.StartNew();
                while (limit.Elapsed < TimeSpan.FromSeconds(20)) {
                    string received = Receive(name, wait);
                    if (received == null)
                        break;
                    if (!paths.Contains(received, StringComparer.OrdinalIgnoreCase))
                        paths.Add(received);
                    wait = TimeSpan.FromMilliseconds(600);
                }
                mutex.ReleaseMutex();
                return paths;
            }
        }

        private static string Receive(string name, TimeSpan wait)
        {
            using (var server = new NamedPipeServerStream(name, PipeDirection.In, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous)) {
                IAsyncResult pending = server.BeginWaitForConnection(null, null);
                if (!pending.AsyncWaitHandle.WaitOne(wait))
                    return null;
                server.EndWaitForConnection(pending);
                using (var reader = new StreamReader(server, Encoding.UTF8))
                    return reader.ReadToEnd();
            }
        }

        private static bool Handover(string name, string path)
        {
            for (int attempt = 0; attempt < 40; attempt++) {
                try {
                    using (var client = new NamedPipeClientStream(".", name, PipeDirection.Out)) {
                        client.Connect(250);
                        byte[] bytes = Encoding.UTF8.GetBytes(path);
                        client.Write(bytes, 0, bytes.Length);
                        return true;
                    }
                } catch (TimeoutException) {
                } catch (IOException) {
                    Thread.Sleep(50);
                }
            }
            return false;
        }

        private static bool Contains(this List<string> list, string value, StringComparer comparer)
        {
            foreach (string item in list)
                if (comparer.Equals(item, value))
                    return true;
            return false;
        }
    }
}
