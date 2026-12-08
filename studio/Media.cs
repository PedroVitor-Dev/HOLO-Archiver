using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace HoloStudio
{
    /// <summary>
    /// Previews of photos, video and audio, and of every entry of a ZIP, 7z, RAR or another format of the compatibility
    /// engine. The entry is extracted, checked against its BLAKE3 or its format's own checksum, into a temporary folder
    /// of this process that is removed when the window closes.
    /// </summary>
    internal sealed partial class Studio
    {
        private const ulong MaxMedia = 2UL << 30;
        /// <summary>The text preview of an entry of another format reads its extracted copy, so it stops at this size.</summary>
        private const ulong MaxExternalText = 16UL << 20;
        /// <summary>
        /// Reaching one entry of a large solid 7z or TAR.GZ can mean decoding most of the container, so entries of
        /// other formats preview by themselves only in containers up to this size; larger ones wait for Carregar prévia.
        /// </summary>
        private const ulong MaxExternalAuto = 256UL << 20;
        private static readonly string[] Images = { ".png", ".jpg", ".jpeg", ".jpe", ".jfif", ".gif", ".bmp", ".dib", ".tif", ".tiff",
            ".ico", ".webp", ".heic", ".heif", ".jxr", ".wdp" };
        private static readonly string[] Videos = { ".mp4", ".m4v", ".mov", ".wmv", ".avi", ".mkv", ".webm", ".3gp", ".mpg", ".mpeg", ".ts" };
        private static readonly string[] Sounds = { ".mp3", ".wav", ".wma", ".m4a", ".aac", ".flac", ".ogg", ".opus" };
        private Grid previewArea;
        private Border mediaHost;
        private Image previewImage;
        private MediaElement previewMedia;
        private DockPanel mediaControls;
        private Button mediaPlay;
        private TextBlock mediaTime, previewNote;
        private DispatcherTimer mediaTimer;
        private bool playing;

        private void WireMedia()
        {
            previewArea = Find<Grid>("PreviewArea");
            mediaHost = Find<Border>("MediaHost");
            previewImage = Find<Image>("PreviewImage");
            previewMedia = Find<MediaElement>("PreviewMedia");
            mediaControls = Find<DockPanel>("MediaControls");
            mediaPlay = Find<Button>("MediaPlay");
            mediaTime = Find<TextBlock>("MediaTime");
            previewNote = Find<TextBlock>("PreviewNote");
            mediaTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(250) };
            mediaTimer.Tick += (sender, args) => ShowMediaTime();
            mediaPlay.Click += (sender, args) => {
                if (playing) previewMedia.Pause(); else previewMedia.Play();
                playing = !playing;
                mediaPlay.Content = playing ? L.T("Pausar") : L.T("Reproduzir");
                if (playing) mediaTimer.Start(); else mediaTimer.Stop();
            };
            Find<Button>("MediaStop").Click += (sender, args) => {
                previewMedia.Stop();
                playing = false;
                mediaPlay.Content = L.T("Reproduzir");
                mediaTimer.Stop();
                ShowMediaTime();
            };
            previewMedia.MediaOpened += (sender, args) => {
                // Shows the first frame of a video without playing it.
                previewMedia.Pause();
                ShowMediaTime();
            };
            previewMedia.MediaEnded += (sender, args) => {
                previewMedia.Stop();
                playing = false;
                mediaPlay.Content = L.T("Reproduzir");
                mediaTimer.Stop();
            };
            previewMedia.MediaFailed += (sender, args) => {
                ResetMedia();
                ShowNote(L.T("O Windows não tem um decodificador para reproduzir este arquivo. Use Extrair para abri-lo em outro programa."));
            };
            Window.Closed += (sender, args) => {
                ResetMedia();
                try {
                    if (Directory.Exists(PreviewCache))
                        Directory.Delete(PreviewCache, true);
                } catch (IOException) { } catch (UnauthorizedAccessException) { }
            };
        }

        private static string PreviewCache
        {
            get {
                return Path.Combine(Path.GetTempPath(), "HOLO Studio", "preview",
                    Process.GetCurrentProcess().Id.ToString(CultureInfo.InvariantCulture));
            }
        }

        internal bool ShowingImage { get { return mediaHost.Visibility == Visibility.Visible && previewImage.Source != null; } }

        internal string PreviewNote { get { return previewNote.Visibility == Visibility.Visible ? previewNote.Text : null; } }

        internal static string MediaKind(string name)
        {
            string extension = (Path.GetExtension(name) ?? "").ToLowerInvariant();
            if (Array.IndexOf(Images, extension) >= 0) return "image";
            if (Array.IndexOf(Videos, extension) >= 0) return "video";
            if (Array.IndexOf(Sounds, extension) >= 0) return "audio";
            return null;
        }

        /// <summary>Text previews escape control characters; many escapes or replacement characters mean binary data.</summary>
        internal static bool LooksBinary(string text)
        {
            if (text.Length == 0)
                return false;
            int odd = 0;
            for (int i = 0; i < text.Length; i++)
                if (text[i] == '�' || (text[i] == '\\' && i + 2 < text.Length && text[i + 1] == 'u' && text[i + 2] == '{'))
                    odd++;
            return odd * 20 > text.Length;
        }

        private void ResetMedia()
        {
            mediaTimer.Stop();
            playing = false;
            mediaPlay.Content = L.T("Reproduzir");
            previewMedia.Stop();
            previewMedia.Close();
            previewMedia.Source = null;
            previewImage.Source = null;
        }

        private void ShowText()
        {
            ResetMedia();
            mediaHost.Visibility = previewNote.Visibility = Visibility.Collapsed;
            preview.Visibility = Visibility.Visible;
        }

        private void ShowNote(string text)
        {
            ResetMedia();
            preview.Text = "";
            preview.Visibility = mediaHost.Visibility = Visibility.Collapsed;
            previewNote.Text = text;
            previewNote.Visibility = Visibility.Visible;
        }

        private void ShowMediaTime()
        {
            TimeSpan position = previewMedia.Position;
            string total = previewMedia.NaturalDuration.HasTimeSpan ? Clock(previewMedia.NaturalDuration.TimeSpan) : "";
            mediaTime.Text = Clock(position) + (total.Length > 0 ? " / " + total : "");
        }

        private static string Clock(TimeSpan time)
        {
            return time.TotalHours >= 1 ? time.ToString(@"h\:mm\:ss", CultureInfo.InvariantCulture)
                : time.ToString(@"m\:ss", CultureInfo.InvariantCulture);
        }

        private bool PreviewsItself
        {
            get { return Archive != null && (!Archive.External || Archive.Bytes <= MaxExternalAuto); }
        }

        /// <summary>
        /// The cached copy of an entry: HOLO entries are named by their BLAKE3, entries of other formats by the
        /// container, its size and date, and the entry's path.
        /// </summary>
        private string PreviewFile(Item item)
        {
            string key = item.Hash;
            if (key == null) {
                var info = new FileInfo(Archive.File);
                string source = Archive.File + "\n" + info.Length.ToString(CultureInfo.InvariantCulture) + "\n"
                    + info.LastWriteTimeUtc.Ticks.ToString(CultureInfo.InvariantCulture) + "\n" + item.Path;
                using (SHA256 sha = SHA256.Create())
                    key = BitConverter.ToString(sha.ComputeHash(Encoding.UTF8.GetBytes(source))).Replace("-", "").ToLowerInvariant();
            }
            return Path.Combine(PreviewCache, key + Path.GetExtension(item.Name));
        }

        /// <summary>Extracts the entry into the preview cache, unless an earlier preview already did.</summary>
        private async Task<bool> CachePreview(Item item, string cached)
        {
            if (File.Exists(cached))
                return true;
            return await Operate(L.F("Preparando a prévia de {0}…", item.Name), async () => {
                Directory.CreateDirectory(PreviewCache);
                await Files.WriteNew(engine, cached, staging => ExtractArguments(item.Path, staging), false);
            }, true);
        }

        /// <summary>The text preview of an entry of another format: the first 16 KB of its extracted copy.</summary>
        private async Task<bool> LoadExternalText(Item item)
        {
            pendingPreview = false;
            if (item.Size > MaxExternalText) {
                previewed = item;
                previewTitle.Text = L.T("PRÉVIA");
                ShowNote(L.F("Fora dos arquivos .holo, a prévia de texto vai até {0}. Este tem {1}. Use Extrair para abri-lo.",
                    Format.Bytes(MaxExternalText), Format.Bytes(item.Size)));
                loadPreview.Visibility = Visibility.Collapsed;
                return true;
            }
            string cached = PreviewFile(item);
            bool done = await CachePreview(item, cached);
            if (!done || SingleSelection() != item)
                return done;
            byte[] head;
            using (var stream = new FileStream(cached, FileMode.Open, FileAccess.Read, FileShare.Read)) {
                head = new byte[(int)Math.Min(16384L, stream.Length)];
                int total = 0, read;
                while (total < head.Length && (read = stream.Read(head, total, head.Length - total)) > 0)
                    total += read;
            }
            ShowTextPreview(item, EscapedText(head));
            return true;
        }

        /// <summary>The same text as the engine's preview command: UTF-8 with control characters escaped as \u{..}.</summary>
        internal static string EscapedText(byte[] bytes)
        {
            string text = Encoding.UTF8.GetString(bytes);
            var result = new StringBuilder(text.Length);
            foreach (char ch in text) {
                if (ch != '\n' && ch != '\r' && ch != '\t' && char.IsControl(ch))
                    result.Append("\\u{").Append(((int)ch).ToString("x", CultureInfo.InvariantCulture)).Append('}');
                else
                    result.Append(ch);
            }
            return result.ToString();
        }

        internal async Task<bool> LoadMedia(Item item, string kind)
        {
            pendingPreview = false;
            if (item.Size > MaxMedia) {
                previewed = item;
                previewTitle.Text = L.T("PRÉVIA");
                ShowNote(L.F("O arquivo tem {0}, grande demais para a prévia. Use Extrair para abri-lo.", Format.Bytes(item.Size)));
                loadPreview.Visibility = Visibility.Collapsed;
                return true;
            }
            string cached = PreviewFile(item);
            bool done = await CachePreview(item, cached);
            if (!done || SingleSelection() != item)
                return done;
            previewed = item;
            loadPreview.Visibility = Visibility.Collapsed;
            ResetMedia();
            preview.Text = "";
            preview.Visibility = previewNote.Visibility = Visibility.Collapsed;
            if (kind == "image") {
                previewTitle.Text = L.T("PRÉVIA DA IMAGEM");
                try {
                    var bitmap = new BitmapImage();
                    bitmap.BeginInit();
                    bitmap.CacheOption = BitmapCacheOption.OnLoad;
                    bitmap.CreateOptions = BitmapCreateOptions.IgnoreColorProfile;
                    bitmap.DecodePixelWidth = 900;
                    bitmap.UriSource = new Uri(cached);
                    bitmap.EndInit();
                    bitmap.Freeze();
                    previewImage.Source = bitmap;
                } catch (Exception error) {
                    if (!(error is NotSupportedException || error is FileFormatException || error is IOException
                          || error is ArgumentException || error is System.Runtime.InteropServices.COMException))
                        throw;
                    ShowNote(L.T("O Windows não tem um decodificador para mostrar esta imagem. Use Extrair para abri-la em outro programa."));
                    return true;
                }
                previewImage.Visibility = Visibility.Visible;
                previewMedia.Visibility = mediaControls.Visibility = Visibility.Collapsed;
                mediaHost.Visibility = Visibility.Visible;
            } else {
                previewTitle.Text = kind == "video" ? L.T("PRÉVIA DO VÍDEO") : L.T("PRÉVIA DO ÁUDIO");
                previewImage.Visibility = Visibility.Collapsed;
                previewMedia.Visibility = kind == "video" ? Visibility.Visible : Visibility.Collapsed;
                mediaControls.Visibility = Visibility.Visible;
                mediaHost.Visibility = Visibility.Visible;
                mediaTime.Text = "";
                previewMedia.Source = new Uri(cached);
                previewMedia.Play();
            }
            return true;
        }
    }
}
