using System;
using System.IO;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace HoloStudio
{
    internal sealed partial class RecompileWizard
    {
        private readonly GameCoverLibrary coverLibrary = new GameCoverLibrary(Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "HOLO", "GameCovers"));
        private RecompileSource coverSource;
        private GameCoverIdentity coverIdentity;
        private ImageSource gameArtwork;
        private CancellationTokenSource coverRequest;
        private bool coverOnline;
        private CoverPlatform? coverProbe;

        private void WireCovers()
        {
            var toggle = Find<CheckBox>("OnlineGameCovers");
            toggle.Checked += (sender, args) => UpdateCover();
            toggle.Unchecked += (sender, args) => UpdateCover();
            window.Closed += (sender, args) => CancelCover();
        }

        private void UpdateCover()
        {
            bool online = Find<CheckBox>("OnlineGameCovers").IsChecked == true;
            CoverPlatform? probe = null;
            if (source != null) {
                if (source.IsGba || SelectedProfile == RecompileProfile.All[0]) probe = CoverPlatform.Gba;
                else if (source.Entry != null && (source.IsN64 || SelectedProfile == RecompileProfile.All[1]
                    || string.Equals(Path.GetExtension(source.Entry), ".rom", StringComparison.OrdinalIgnoreCase)))
                    probe = CoverPlatform.N64;
            }
            if (source != coverSource || online != coverOnline || probe != coverProbe) {
                CancelCover();
                coverSource = source;
                coverIdentity = null;
                gameArtwork = null;
                coverOnline = online;
                coverProbe = probe;
                if (source != null) {
                    coverRequest = new CancellationTokenSource();
                    LoadCover(source, probe, online, coverRequest);
                }
            }
            PaintCover();
        }

        private async void LoadCover(RecompileSource entry, CoverPlatform? cartridge, bool online, CancellationTokenSource request)
        {
            var token = request.Token;
            try {
                GameCoverIdentity key;
                if (cartridge.HasValue) {
                    // Use the same header validation as recompilation without
                    // taking ownership of the wizard's foreground engine.
                    bool n64 = cartridge == CoverPlatform.N64;
                    using (var probe = new Engine(engine.Executable))
                    using (token.Register(probe.Cancel)) {
                        string code = (await entry.InspectCartridge(probe, n64)).Code;
                        key = n64 ? GameCoverIdentity.N64(code) : GameCoverIdentity.Gba(code);
                    }
                } else {
                    key = await Task.Run(() => GameCoverIdentity.ReadLocal(entry), token);
                }
                if (coverRequest != request || key == null) return;
                coverIdentity = key;
                PaintCover();
                var artwork = await coverLibrary.FindAsync(key, online, token);
                if (coverRequest == request) gameArtwork = artwork;
            } catch (OperationCanceledException) { }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            catch (System.ComponentModel.Win32Exception) { }
            finally {
                bool current = coverRequest == request;
                request.Dispose();
                if (current) {
                    coverRequest = null;
                    PaintCover();
                }
            }
        }

        private void CancelCover()
        {
            var request = coverRequest;
            coverRequest = null;
            if (request != null) request.Cancel();
        }

        private void PaintCover()
        {
            var profile = coverIdentity == null ? SelectedProfile ?? CoverHint(coverSource) : CoverProfile(coverIdentity.Platform);
            ImageSource image = gameArtwork ?? (profile == null ? null : profile.Cover);
            string caption = gameArtwork != null ? L.F("Capa do jogo · {0}", GameCoverLibrary.Provider(coverIdentity.Platform))
                : coverIdentity != null && coverOnline && coverRequest != null ? L.T("Buscando capa do jogo…") : L.T("Capa do console");
            SetCover("OriginGameCover", "OriginCoverCaption", coverSource == null ? null : image, caption);
            SetCover("AnalysisGameCover", "AnalysisCoverCaption", image, caption);
        }

        private void SetCover(string imageName, string captionName, ImageSource image, string caption)
        {
            var preview = Find<Image>(imageName);
            var label = Find<TextBlock>(captionName);
            preview.Source = image;
            preview.Visibility = label.Visibility = image == null ? Visibility.Collapsed : Visibility.Visible;
            label.Text = caption;
        }

        private static RecompileProfile CoverProfile(CoverPlatform platform)
        {
            switch (platform) {
                case CoverPlatform.Gba: return RecompileProfile.All[0];
                case CoverPlatform.N64: return RecompileProfile.All[1];
                case CoverPlatform.Ps3: return RecompileProfile.All[5];
                default: return RecompileProfile.All[2];
            }
        }

        private static RecompileProfile CoverHint(RecompileSource entry)
        {
            if (entry == null) return null;
            switch (Path.GetExtension(entry.Name).ToLowerInvariant()) {
                case ".gba": return RecompileProfile.All[0];
                case ".v64": case ".n64": case ".z64": return RecompileProfile.All[1];
                case ".gcm": case ".dol": case ".wbfs": return RecompileProfile.All[2];
                case ".xex": return RecompileProfile.All[3];
                case ".nro": case ".nsp": case ".nso": case ".xci": case ".nca": return RecompileProfile.All[4];
                case ".self": case ".sprx": case ".pkg": return RecompileProfile.All[5];
                default: return null;
            }
        }
    }
}
