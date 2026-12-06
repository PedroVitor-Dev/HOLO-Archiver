using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Security.Authentication;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Media.Imaging;

namespace HoloStudio
{
    internal sealed class GameCoverLibrary
    {
        private const int MaxImage = 4 * 1024 * 1024;
        private const int MaxCatalog = 512 * 1024;
        private static readonly Lazy<HttpClient> Client = new Lazy<HttpClient>(() => new HttpClient(new HttpClientHandler {
            AllowAutoRedirect = false, AutomaticDecompression = DecompressionMethods.GZip | DecompressionMethods.Deflate,
            SslProtocols = SslProtocols.Tls12
        }));
        private static readonly ConcurrentDictionary<CoverPlatform, Dictionary<string, string>> Catalogs =
            new ConcurrentDictionary<CoverPlatform, Dictionary<string, string>>();
        private readonly string cache;

        internal GameCoverLibrary(string cacheDirectory) { cache = cacheDirectory; }

        internal static string Provider(CoverPlatform platform)
        {
            return Cartridge(platform) ? "Libretro" : "GameTDB";
        }

        internal async Task<BitmapSource> FindAsync(GameCoverIdentity game, bool online, CancellationToken cancel)
        {
            string path = Path.Combine(cache, game.Platform + "-" + game.Code + ".img");
            var local = await Task.Run(() => ReadCached(path), cancel).ConfigureAwait(false);
            if (local != null || !online) return local;

            using (var limit = CancellationTokenSource.CreateLinkedTokenSource(cancel)) {
                limit.CancelAfter(TimeSpan.FromSeconds(8));
                try {
                    var urls = Cartridge(game.Platform)
                        ? await CartridgeUrls(game, limit.Token).ConfigureAwait(false)
                        : DiscUrls(game);
                    foreach (var url in urls) {
                        var data = await Download(url, MaxImage, limit.Token).ConfigureAwait(false);
                        var cover = Decode(data);
                        if (cover == null) continue;
                        limit.Token.ThrowIfCancellationRequested();
                        Store(path, data);
                        return cover;
                    }
                } catch (OperationCanceledException) { }
                catch (ObjectDisposedException) { }
                catch (HttpRequestException) { }
                catch (WebException) { }
                catch (IOException) { }
                catch (NotSupportedException) { }
                catch (SerializationException) { }
            }
            return null;
        }

        private static bool Cartridge(CoverPlatform platform)
        {
            return platform == CoverPlatform.Gba || platform == CoverPlatform.N64;
        }

        private static async Task<IEnumerable<Uri>> CartridgeUrls(GameCoverIdentity game, CancellationToken cancel)
        {
            bool gba = game.Platform == CoverPlatform.Gba;
            string system = gba ? "GBA" : "N64";
            Dictionary<string, string> catalog;
            if (!Catalogs.TryGetValue(game.Platform, out catalog)) {
                var address = new Uri("https://github.com/niemasd/GameDB-" + system +
                    "/releases/latest/download/" + system + ".titles.json");
                var data = await Download(address, MaxCatalog, cancel).ConfigureAwait(false);
                if (data == null) return Enumerable.Empty<Uri>();
                using (var stream = new MemoryStream(data))
                    catalog = (Dictionary<string, string>)new DataContractJsonSerializer(typeof(Dictionary<string, string>),
                        new DataContractJsonSerializerSettings { UseSimpleDictionaryFormat = true }).ReadObject(stream);
                if (catalog == null) return Enumerable.Empty<Uri>();
                Catalogs.TryAdd(game.Platform, catalog);
            }

            string title;
            if (gba) {
                if (!catalog.TryGetValue(game.Code, out title)) return Enumerable.Empty<Uri>();
            } else {
                var found = catalog.Where(entry => entry.Key.Length >= 9 && entry.Key.StartsWith("NUS-", StringComparison.Ordinal)
                        && string.CompareOrdinal(entry.Key, 5, game.Code, 0, 3) == 0)
                    .Select(entry => entry.Value).Distinct(StringComparer.Ordinal).Take(2).ToArray();
                if (found.Length != 1) return Enumerable.Empty<Uri>();
                title = found[0];
            }
            if (string.IsNullOrWhiteSpace(title) || title.Length > 180) return Enumerable.Empty<Uri>();

            string folder = gba ? "Nintendo_-_Game_Boy_Advance" : "Nintendo_-_Nintendo_64";
            string baseUrl = "https://raw.githubusercontent.com/libretro-thumbnails/" + folder + "/master/Named_Boxarts/";
            string region = CartridgeRegion(game.Code[game.Code.Length - 1]);
            string[] regions = region == "USA" || region == "Europe"
                ? new[] { region, "USA, Europe", "World" } : new[] { region, "World" };
            return Names(title).SelectMany(name => regions.Distinct(StringComparer.Ordinal).Select(r =>
                new Uri(baseUrl + Uri.EscapeDataString(name + " (" + r + ").png")))).Take(9);
        }

        private static IEnumerable<string> Names(string title)
        {
            // The catalog may append a re-release tag to the original title.
            int suffix = title.IndexOf(" (", StringComparison.Ordinal);
            string name = (suffix < 0 ? title : title.Substring(0, suffix)).Trim();
            string separated = name.Replace(": ", " - ");
            string normalized = string.Concat(separated.Normalize(NormalizationForm.FormD)
                .Where(c => CharUnicodeInfo.GetUnicodeCategory(c) != UnicodeCategory.NonSpacingMark))
                .Replace('’', '\'');
            int subtitle = normalized.IndexOf(" - ", StringComparison.Ordinal);
            string article = normalized.StartsWith("The ", StringComparison.Ordinal)
                ? (subtitle <= 4 ? normalized.Substring(4) + ", The"
                    : normalized.Substring(4, subtitle - 4) + ", The" + normalized.Substring(subtitle))
                : normalized;
            return new[] { article, normalized, separated, name }
                .Where(value => value.Length > 0 && !value.Any(char.IsControl))
                .Select(value => new string(value.Select(c => @"&*/:""<>?\|".IndexOf(c) >= 0 ? '_' : c).ToArray()))
                .Distinct(StringComparer.Ordinal);
        }

        private static string CartridgeRegion(char country)
        {
            switch (country) {
                case 'E': return "USA";
                case 'P': return "Europe";
                case 'J': return "Japan";
                case 'D': return "Germany";
                case 'F': return "France";
                case 'S': return "Spain";
                case 'I': return "Italy";
                case 'U': return "Australia";
                case 'K': return "Korea";
                case 'C': return "China";
                default: return "World";
            }
        }

        private static IEnumerable<Uri> DiscUrls(GameCoverIdentity game)
        {
            bool ps3 = game.Platform == CoverPlatform.Ps3;
            char country = game.Code[ps3 ? 2 : 3];
            string region;
            switch (country) {
                case 'E': region = ps3 ? "EN" : "US"; break;
                case 'U': region = ps3 ? "US" : "AU"; break;
                case 'J': region = "JA"; break;
                case 'K': region = "KO"; break;
                case 'D': region = "DE"; break;
                case 'F': region = "FR"; break;
                case 'S': region = "ES"; break;
                case 'I': region = "IT"; break;
                case 'A': region = "ZH"; break;
                default: region = "EN"; break;
            }
            string folder = ps3 ? "ps3" : "wii";
            return new[] { region, "EN", "US" }.Distinct(StringComparer.Ordinal)
                .Select(r => new Uri("https://art.gametdb.com/" + folder + "/cover/" + r + "/" + game.Code + (ps3 ? ".jpg" : ".png")));
        }

        private static async Task<byte[]> Download(Uri uri, int maximum, CancellationToken cancel)
        {
            for (int redirects = 0; redirects <= 2 && IsProviderUri(uri); redirects++) {
                using (var response = await Client.Value.GetAsync(uri, HttpCompletionOption.ResponseHeadersRead, cancel).ConfigureAwait(false)) {
                    var location = response.Headers.Location;
                    if ((int)response.StatusCode >= 300 && (int)response.StatusCode < 400 && location != null) {
                        uri = location.IsAbsoluteUri ? location : new Uri(uri, location);
                        continue;
                    }
                    if (!response.IsSuccessStatusCode || response.Content.Headers.ContentLength.GetValueOrDefault() > maximum)
                        return null;
                    // The overall deadline also applies after the headers have arrived.
                    using (cancel.Register(response.Dispose))
                    using (var stream = await response.Content.ReadAsStreamAsync().ConfigureAwait(false))
                    using (var output = new MemoryStream()) {
                        var buffer = new byte[16384];
                        int count;
                        while ((count = await stream.ReadAsync(buffer, 0, buffer.Length, cancel).ConfigureAwait(false)) != 0) {
                            if (output.Length + count > maximum) return null;
                            output.Write(buffer, 0, count);
                        }
                        return output.ToArray();
                    }
                }
            }
            return null;
        }

        private static bool IsProviderUri(Uri uri)
        {
            if (uri.Scheme != Uri.UriSchemeHttps || !uri.IsDefaultPort || uri.UserInfo.Length != 0) return false;
            switch (uri.Host) {
                case "github.com": return uri.AbsolutePath.StartsWith("/niemasd/GameDB-", StringComparison.Ordinal);
                case "release-assets.githubusercontent.com": case "objects.githubusercontent.com":
                case "raw.githubusercontent.com": case "art.gametdb.com": return true;
                default: return false;
            }
        }

        private static BitmapSource ReadCached(string path)
        {
            try {
                if (!File.Exists(path)) return null;
                using (var reader = new BinaryReader(File.OpenRead(path))) {
                    if (reader.BaseStream.Length > MaxImage) return null;
                    return Decode(reader.ReadBytes(MaxImage + 1));
                }
            } catch (IOException) { return null; }
            catch (UnauthorizedAccessException) { return null; }
        }

        private static BitmapSource Decode(byte[] data)
        {
            if (data == null || data.Length < 8 || data.Length > MaxImage) return null;
            bool png = data[0] == 0x89 && data[1] == 0x50 && data[2] == 0x4e && data[3] == 0x47;
            bool jpeg = data[0] == 0xff && data[1] == 0xd8 && data[2] == 0xff;
            if (!png && !jpeg) return null;
            try {
                using (var stream = new MemoryStream(data))
                    return GbaMenuLook.LoadArtwork(stream);
            } catch (IOException) { return null; }
            catch (FormatException) { return null; }
            catch (NotSupportedException) { return null; }
            catch (ArgumentException) { return null; }
            catch (System.Runtime.InteropServices.COMException) { return null; }
        }

        private static void Store(string path, byte[] data)
        {
            string pending = path + "." + Guid.NewGuid().ToString("N");
            try {
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(pending, data);
                if (File.Exists(path)) File.Replace(pending, path, null);
                else File.Move(pending, path);
            } catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            finally {
                try { File.Delete(pending); }
                catch (IOException) { }
                catch (UnauthorizedAccessException) { }
            }
        }
    }
}
