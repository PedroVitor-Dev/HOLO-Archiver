using System;
using System.IO;
using System.Net;
using System.Net.Http;
using System.Runtime.Serialization;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

namespace HoloStudio
{
    /// <summary>Updates from GitHub: a daily check when the Studio opens, a menu command and a status bar button.</summary>
    internal sealed partial class Studio
    {
        private Release update;
        private CancellationTokenSource download;

        private void WireUpdates()
        {
            Button button = Find<Button>("UpdateButton");
            button.Click += async (sender, args) => {
                if (update != null)
                    await OfferUpdate(update);
            };
            Window.Loaded += async (sender, args) => {
                if (!settings.Persist || Unattended || !settings.CheckUpdates || Updater.Current == null || Updater.Packaged)
                    return;
                if (DateTime.UtcNow - new DateTime(settings.LastUpdateCheck, DateTimeKind.Utc) < TimeSpan.FromHours(20))
                    return;
                // Let the window and any file it opens come first.
                await Task.Delay(TimeSpan.FromSeconds(2));
                await CheckForUpdates(false);
            };
        }

        /// <summary>Stops a download in progress, like Cancelar does for the engine.</summary>
        private void CancelDownload()
        {
            CancellationTokenSource running = download;
            if (running != null)
                running.Cancel();
        }

        /// <summary>Looks for a newer release. When asked from the menu it always answers; otherwise it stays quiet.</summary>
        internal async Task CheckForUpdates(bool asked)
        {
            Release release = null;
            string error = null;
            try {
                using (var limit = new CancellationTokenSource(TimeSpan.FromSeconds(25)))
                    release = await Updater.Latest(limit.Token);
            } catch (HttpRequestException failure) {
                error = failure.InnerException != null ? failure.InnerException.Message : failure.Message;
            } catch (OperationCanceledException) {
                error = L.T("O GitHub demorou demais para responder.");
            } catch (IOException failure) {
                error = failure.Message;
            } catch (WebException failure) {
                error = failure.Message;
            } catch (SerializationException) {
                error = L.T("A resposta do GitHub veio num formato inesperado.");
            } catch (UriFormatException) {
                error = L.T("A resposta do GitHub trouxe um endereço inválido.");
            }
            settings.LastUpdateCheck = DateTime.UtcNow.Ticks;
            if (release != null && Updater.Newer(release)) {
                ShowUpdate(release);
                bool announce = asked || settings.NotifiedUpdate != release.Tag;
                settings.NotifiedUpdate = release.Tag;
                settings.Save();
                if (announce && !busy && !Unattended)
                    await OfferUpdate(release);
                return;
            }
            settings.Save();
            if (!asked || Unattended)
                return;
            if (error != null)
                ShowError(L.T("Não foi possível procurar atualizações"), L.F("{0} Confira a conexão e tente de novo.", error));
            else if (Updater.Current == null)
                Prompt.Show(Window, PromptKind.Info, L.T("Versão de desenvolvimento"),
                    release == null ? L.T("Esta é uma versão compilada do código. A versão publicada mais recente está na página de versões.")
                    : L.F("Esta é uma versão compilada do código. A versão publicada mais recente é a {0}.", release.Version), null, L.T("OK"));
            else
                Prompt.Show(Window, PromptKind.Success, L.T("O HOLO Studio está atualizado"),
                    L.F("Você tem a versão {0}, a mais recente publicada no GitHub.", Program.Version), null, L.T("OK"));
        }

        /// <summary>For documentation captures: the offer for a made-up newer release.</summary>
        internal Task OfferUpdateSample()
        {
            var release = new Release {
                Tag = "v9.9.0", Version = new Version(9, 9, 0), Page = Updater.Releases,
                Notes = "Novidades desta versão:\n- Extrair liberando espaço, para discos sem lugar para o .holo e os arquivos.\n"
                    + "- Submenu HOLO único no Explorador."
            };
            ShowUpdate(release);
            return OfferUpdate(release);
        }

        private void ShowUpdate(Release release)
        {
            update = release;
            Button button = Find<Button>("UpdateButton");
            button.Content = L.F("Atualizar para {0}", release.Version);
            button.ToolTip = L.F("O HOLO Studio {0} foi publicado no GitHub", release.Version);
            button.Visibility = Visibility.Visible;
        }

        private async Task OfferUpdate(Release release)
        {
            string notes = release.Notes.Trim();
            if (notes.Length > 900)
                notes = notes.Substring(0, 900).TrimEnd() + "…";
            int choice = Prompt.Show(Window, PromptKind.Brand, L.F("HOLO Studio {0} disponível", release.Version),
                L.F("Você usa a versão {0}. A atualização vem da página oficial do projeto no GitHub, é conferida pelo SHA-256 publicado e mantém seus arquivos e preferências.", Program.Version),
                notes.Length == 0 ? null : notes, L.T("Atualizar agora"), L.T("Ver novidades"), L.T("Depois"));
            if (choice == 0)
                await InstallUpdate(release);
            else if (choice == 1)
                Shell.OpenDocument(release.Page);
        }

        /// <summary>Downloads and checks the installer, starts it and closes the Studio so it can be replaced.</summary>
        internal async Task<bool> InstallUpdate(Release release)
        {
            if (!Updater.Installed) {
                if (Unattended)
                    return false;
                if (Prompt.Show(Window, PromptKind.Info, L.T("Baixe a nova versão"),
                    L.T("Esta cópia do HOLO Studio não foi instalada pelo instalador, então não pode se atualizar sozinha. Baixe o HOLO-Studio-Setup.exe na página da versão."),
                    null, L.T("Abrir a página"), L.T("Cancelar")) == 0)
                    Shell.OpenDocument(release.Page);
                return false;
            }
            string setup = null;
            bool done = await Operate(L.F("Baixando o HOLO Studio {0}…", release.Version), async () => {
                using (var cancel = new CancellationTokenSource()) {
                    download = cancel;
                    try {
                        IProgress<EngineProgress> progress = BeginProgress(L.F("Baixando o HOLO Studio {0}", release.Version), false);
                        try {
                            setup = await Updater.Download(release, progress, cancel.Token);
                        } catch (HttpRequestException failure) {
                            throw new IOException(L.F("Não foi possível baixar a atualização do GitHub: {0}",
                                failure.InnerException != null ? failure.InnerException.Message : failure.Message));
                        }
                        await FinishProgress();
                    } finally {
                        EndProgress();
                        download = null;
                    }
                }
            });
            if (!done || setup == null)
                return false;
            SetStatus(L.F("Abrindo o instalador do HOLO Studio {0}…", release.Version), Tone.Busy);
            Updater.Install(setup);
            Window.Close();
            return true;
        }
    }
}
