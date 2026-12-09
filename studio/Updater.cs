using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Runtime.InteropServices;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Security.Authentication;
using System.Security.Cryptography;
using System.Threading;
using System.Threading.Tasks;

namespace HoloStudio
{
    /// <summary>A published release of HOLO Studio with its installer.</summary>
    internal sealed class Release
    {
        internal string Tag;
        internal Version Version;
        internal string Notes;
        internal string Page;
        internal Uri Setup;
        internal long SetupSize;
        internal Uri Checksum;
    }

    /// <summary>
    /// Finds the latest release on GitHub, downloads its installer, checks it against the release's SHA-256 and
    /// starts it. Only the GitHub API and GitHub's download hosts are contacted, over HTTPS, with no personal data.
    /// </summary>
    internal static class Updater
    {
        internal const string Project = "https://github.com/PedroVitor-Dev/HOLO-Archiver";
        internal const string Releases = Project + "/releases/latest";
        private const string Api = "https://api.github.com/repos/PedroVitor-Dev/HOLO-Archiver/releases/latest";
        private const string SetupName = "HOLO-Studio-Setup.exe";
        private const long MaxSetup = 512L * 1024 * 1024;
        private const int MaxText = 1024 * 1024;

        private static readonly Lazy<HttpClient> Client = new Lazy<HttpClient>(() => {
            var client = new HttpClient(new HttpClientHandler {
                AllowAutoRedirect = false, AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate,
                SslProtocols = SslProtocols.Tls12
            });
            client.Timeout = Timeout.InfiniteTimeSpan;
            client.DefaultRequestHeaders.UserAgent.Add(new ProductInfoHeaderValue("HOLO-Studio", Program.Version));
            return client;
        });

        /// <summary>The running version, or null for a development build.</summary>
        internal static Version Current
        {
            get {
                Version version;
                return Version.TryParse(Program.Version, out version) ? version : null;
            }
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetCurrentPackageFullName(ref int length, System.Text.StringBuilder name);

        private const int NoPackage = 15700;

        /// <summary>
        /// Whether this copy runs from an MSIX package, as a Microsoft Store installation does. The Store delivers
        /// its updates and the package folder is read-only, so such a copy never looks for releases on GitHub.
        /// </summary>
        internal static bool Packaged
        {
            get {
                int length = 0;
                try {
                    return GetCurrentPackageFullName(ref length, null) != NoPackage;
                } catch (EntryPointNotFoundException) {
                    return false;
                }
            }
        }

        /// <summary>Whether this copy runs from the per-user installation that the installer updates.</summary>
        internal static bool Installed
        {
            get {
                string root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                    "Programs", "HOLO Studio");
                string running = AppDomain.CurrentDomain.BaseDirectory.TrimEnd(Path.DirectorySeparatorChar);
                return string.Equals(Path.GetFullPath(running), Path.GetFullPath(root), StringComparison.OrdinalIgnoreCase)
                    && File.Exists(Path.Combine(root, ".holo-studio-install"));
            }
        }

        /// <summary>The latest published release, or null when it has no installer for this build.</summary>
        internal static async Task<Release> Latest(CancellationToken cancel)
        {
            byte[] json = await Fetch(new Uri(Api), MaxText, null, null, cancel).ConfigureAwait(false);
            GitHubRelease data;
            using (var stream = new MemoryStream(json))
                data = (GitHubRelease)new DataContractJsonSerializer(typeof(GitHubRelease)).ReadObject(stream);
            Version version;
            string tag = data.Tag ?? "";
            if (data.Draft || data.Prerelease || !Version.TryParse(tag.TrimStart('v', 'V'), out version))
                return null;
            GitHubAsset setup = (data.Assets ?? new GitHubAsset[0]).FirstOrDefault(asset => asset.Name == SetupName);
            GitHubAsset checksum = (data.Assets ?? new GitHubAsset[0]).FirstOrDefault(asset => asset.Name == SetupName + ".sha256");
            if (setup == null || checksum == null)
                return null;
            return new Release {
                Tag = tag, Version = version, Notes = data.Body ?? "", Page = data.Page ?? Releases,
                Setup = new Uri(setup.Download), SetupSize = setup.Size, Checksum = new Uri(checksum.Download)
            };
        }

        /// <summary>Whether the release is newer than this build.</summary>
        internal static bool Newer(Release release)
        {
            Version current = Current;
            return release != null && current != null && release.Version > current;
        }

        /// <summary>Downloads and checks the installer into a temporary file and returns its path.</summary>
        internal static async Task<string> Download(Release release, IProgress<EngineProgress> progress, CancellationToken cancel)
        {
            string text = System.Text.Encoding.ASCII.GetString(
                await Fetch(release.Checksum, MaxText, null, null, cancel).ConfigureAwait(false));
            string expected = text.Split(new[] { ' ', '\t', '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries).FirstOrDefault();
            if (expected == null || expected.Length != 64)
                throw new IOException(L.T("A versão publicada não traz um SHA-256 válido para o instalador."));
            string path = Path.Combine(Path.GetTempPath(), "HOLO-Studio-Setup-" + release.Version + "-"
                + Guid.NewGuid().ToString("N").Substring(0, 8) + ".exe");
            try {
                using (var hash = SHA256.Create())
                using (var output = new FileStream(path, FileMode.CreateNew, FileAccess.Write)) {
                    await Fetch(release.Setup, MaxSetup, output, (count, total) => {
                        if (progress != null)
                            progress.Report(new EngineProgress { DoneBytes = (ulong)count, TotalBytes = (ulong)Math.Max(total, 0) });
                    }, cancel, hash).ConfigureAwait(false);
                    string actual = BitConverter.ToString(hash.Hash).Replace("-", "").ToLowerInvariant();
                    if (actual != expected.ToLowerInvariant())
                        throw new IOException(L.T("O instalador baixado não confere com o SHA-256 publicado. Nada foi instalado."));
                }
                string product = FileVersionInfo.GetVersionInfo(path).ProductVersion ?? "";
                if (product != release.Version.ToString())
                    throw new IOException(L.F("O instalador baixado é de outra versão ({0}). Nada foi instalado.", product));
                return path;
            } catch {
                try { File.Delete(path); } catch (IOException) { } catch (UnauthorizedAccessException) { }
                throw;
            }
        }

        /// <summary>Starts the installer, which waits for this process to close and then updates it.</summary>
        internal static void Install(string setup)
        {
            Process.Start(new ProcessStartInfo(setup, "--wait-for " + Process.GetCurrentProcess().Id) { UseShellExecute = true });
        }

        /// <summary>GitHub's API, its release pages and the hosts that serve release files.</summary>
        private static bool Allowed(Uri uri)
        {
            if (uri.Scheme != Uri.UriSchemeHttps)
                return false;
            string host = uri.Host.ToLowerInvariant();
            return host == "api.github.com" || host == "github.com" || host.EndsWith(".githubusercontent.com", StringComparison.Ordinal);
        }

        /// <summary>
        /// Gets a resource from an allowed host, following up to five redirects to allowed hosts, into memory or into
        /// the output stream, hashing what is written when a hash is given.
        /// </summary>
        private static async Task<byte[]> Fetch(Uri uri, long limit, Stream output, Action<long, long> report,
            CancellationToken cancel, HashAlgorithm hash = null)
        {
            for (int hop = 0; hop < 6; hop++) {
                if (!Allowed(uri))
                    throw new IOException(L.F("O HOLO recusou um endereço inseguro ou fora do GitHub: {0}", uri.GetLeftPart(UriPartial.Authority)));
                using (var limitTime = CancellationTokenSource.CreateLinkedTokenSource(cancel)) {
                    limitTime.CancelAfter(output == null ? TimeSpan.FromSeconds(20) : TimeSpan.FromMinutes(30));
                    var request = new HttpRequestMessage(HttpMethod.Get, uri);
                    if (uri.Host == "api.github.com")
                        request.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/vnd.github+json"));
                    using (HttpResponseMessage response = await Client.Value.SendAsync(request,
                        HttpCompletionOption.ResponseHeadersRead, limitTime.Token).ConfigureAwait(false)) {
                        int code = (int)response.StatusCode;
                        if (code >= 300 && code < 400 && response.Headers.Location != null) {
                            uri = response.Headers.Location.IsAbsoluteUri ? response.Headers.Location
                                : new Uri(uri, response.Headers.Location);
                            continue;
                        }
                        if (!response.IsSuccessStatusCode)
                            throw new IOException(L.F("O GitHub respondeu {0} ao procurar a atualização.", code));
                        long total = response.Content.Headers.ContentLength ?? -1;
                        if (total > limit)
                            throw new IOException(L.T("O arquivo da atualização é maior que o esperado."));
                        using (Stream input = await response.Content.ReadAsStreamAsync().ConfigureAwait(false)) {
                            var memory = output == null ? new MemoryStream() : null;
                            Stream target = output ?? memory;
                            var buffer = new byte[81920];
                            long count = 0;
                            int read;
                            while ((read = await input.ReadAsync(buffer, 0, buffer.Length, limitTime.Token).ConfigureAwait(false)) > 0) {
                                count += read;
                                if (count > limit)
                                    throw new IOException(L.T("O arquivo da atualização é maior que o esperado."));
                                await target.WriteAsync(buffer, 0, read, limitTime.Token).ConfigureAwait(false);
                                if (hash != null)
                                    hash.TransformBlock(buffer, 0, read, null, 0);
                                if (report != null)
                                    report(count, total);
                            }
                            if (hash != null)
                                hash.TransformFinalBlock(new byte[0], 0, 0);
                            if (total >= 0 && count != total)
                                throw new IOException(L.T("O download da atualização terminou incompleto."));
                            return memory == null ? null : memory.ToArray();
                        }
                    }
                }
            }
            throw new IOException(L.T("O GitHub redirecionou o download vezes demais."));
        }

        [DataContract]
        private sealed class GitHubRelease
        {
            [DataMember(Name = "tag_name")] public string Tag { get; set; }
            [DataMember(Name = "html_url")] public string Page { get; set; }
            [DataMember(Name = "body")] public string Body { get; set; }
            [DataMember(Name = "draft")] public bool Draft { get; set; }
            [DataMember(Name = "prerelease")] public bool Prerelease { get; set; }
            [DataMember(Name = "assets")] public GitHubAsset[] Assets { get; set; }
        }

        [DataContract]
        private sealed class GitHubAsset
        {
            [DataMember(Name = "name")] public string Name { get; set; }
            [DataMember(Name = "browser_download_url")] public string Download { get; set; }
            [DataMember(Name = "size")] public long Size { get; set; }
        }
    }
}
