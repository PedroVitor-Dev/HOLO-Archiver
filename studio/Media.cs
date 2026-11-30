using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace HoloStudio
{
    /// <summary>
    /// Previews of photos, video and audio. The entry is extracted, checked against its BLAKE3, into a temporary
    /// folder of this process that is removed when the window closes.
    /// </summary>
    internal sealed partial class Studio
    {
        private const ulong MaxMedia = 2UL << 30;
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
                mediaPlay.Content = playing ? "Pausar" : "Reproduzir";
                if (playing) mediaTimer.Start(); else mediaTimer.Stop();
            };
            Find<Button>("MediaStop").Click += (sender, args) => {
                previewMedia.Stop();
                playing = false;
                mediaPlay.Content = "Reproduzir";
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
                mediaPlay.Content = "Reproduzir";
                mediaTimer.Stop();
            };
            previewMedia.MediaFailed += (sender, args) => {
                ResetMedia();
                ShowNote("O Windows não tem um decodificador para reproduzir este arquivo. Use Extrair para abri-lo em outro programa.");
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
            mediaPlay.Content = "Reproduzir";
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

        internal async Task<bool> LoadMedia(Item item, string kind)
        {
            pendingPreview = false;
            if (item.Size > MaxMedia) {
                previewed = item;
                previewTitle.Text = "PRÉVIA";
                ShowNote("O arquivo tem " + Format.Bytes(item.Size) + ", grande demais para a prévia. Use Extrair para abri-lo.");
                return true;
            }
            string cached = Path.Combine(PreviewCache, (item.Hash ?? Guid.NewGuid().ToString("N")) + Path.GetExtension(item.Name));
            bool done = true;
            if (!File.Exists(cached))
                done = await Operate("Preparando a prévia de " + item.Name + "…", async () => {
                    Directory.CreateDirectory(PreviewCache);
                    await Files.WriteNew(engine, cached, staging => Paths.Reader("extract", Archive.File, item.Path, staging), false);
                }, true);
            if (!done || SingleSelection() != item)
                return done;
            previewed = item;
            loadPreview.Visibility = Visibility.Collapsed;
            ResetMedia();
            preview.Text = "";
            preview.Visibility = previewNote.Visibility = Visibility.Collapsed;
            if (kind == "image") {
                previewTitle.Text = "PRÉVIA DA IMAGEM";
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
                    ShowNote("O Windows não tem um decodificador para mostrar esta imagem. Use Extrair para abri-la em outro programa.");
                    return true;
                }
                previewImage.Visibility = Visibility.Visible;
                previewMedia.Visibility = mediaControls.Visibility = Visibility.Collapsed;
                mediaHost.Visibility = Visibility.Visible;
            } else {
                previewTitle.Text = kind == "video" ? "PRÉVIA DO VÍDEO" : "PRÉVIA DO ÁUDIO";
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
