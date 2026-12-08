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
                if (!settings.Persist || Unattended || !settings.CheckUpdates || Updater.Current == null)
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
                error = "O GitHub demorou demais para responder.";
            } catch (IOException failure) {
                error = failure.Message;
            } catch (WebException failure) {
                error = failure.Message;
            } catch (SerializationException) {
                error = "A resposta do GitHub veio num formato inesperado.";
            } catch (UriFormatException) {
                error = "A resposta do GitHub trouxe um endereço inválido.";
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
                ShowError("Não foi possível procurar atualizações", error + " Confira a conexão e tente de novo.");
            else if (Updater.Current == null)
                Prompt.Show(Window, PromptKind.Info, "Versão de desenvolvimento",
                    "Esta é uma versão compilada do código. A versão publicada mais recente é a "
                    + (release == null ? "indicada na página de versões" : release.Version.ToString()) + ".", null, "OK");
            else
                Prompt.Show(Window, PromptKind.Success, "O HOLO Studio está atualizado",
                    "Você tem a versão " + Program.Version + ", a mais recente publicada no GitHub.", null, "OK");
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
            button.Content = "Atualizar para " + release.Version;
            button.ToolTip = "O HOLO Studio " + release.Version + " foi publicado no GitHub";
            button.Visibility = Visibility.Visible;
        }

        private async Task OfferUpdate(Release release)
        {
            string notes = release.Notes.Trim();
            if (notes.Length > 900)
                notes = notes.Substring(0, 900).TrimEnd() + "…";
            int choice = Prompt.Show(Window, PromptKind.Brand, "HOLO Studio " + release.Version + " disponível",
                "Você usa a versão " + Program.Version + ". A atualização vem da página oficial do projeto no GitHub, é "
                + "conferida pelo SHA-256 publicado e mantém seus arquivos e preferências.",
                notes.Length == 0 ? null : notes, "Atualizar agora", "Ver novidades", "Depois");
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
                if (Prompt.Show(Window, PromptKind.Info, "Baixe a nova versão",
                    "Esta cópia do HOLO Studio não foi instalada pelo instalador, então não pode se atualizar sozinha. "
                    + "Baixe o HOLO-Studio-Setup.exe na página da versão.", null, "Abrir a página", "Cancelar") == 0)
                    Shell.OpenDocument(release.Page);
                return false;
            }
            string setup = null;
            bool done = await Operate("Baixando o HOLO Studio " + release.Version + "…", async () => {
                using (var cancel = new CancellationTokenSource()) {
                    download = cancel;
                    try {
                        IProgress<EngineProgress> progress = BeginProgress("Baixando o HOLO Studio " + release.Version, false);
                        try {
                            setup = await Updater.Download(release, progress, cancel.Token);
                        } catch (HttpRequestException failure) {
                            throw new IOException("Não foi possível baixar a atualização do GitHub: "
                                + (failure.InnerException != null ? failure.InnerException.Message : failure.Message));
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
            SetStatus("Abrindo o instalador do HOLO Studio " + release.Version + "…", Tone.Busy);
            Updater.Install(setup);
            Window.Close();
            return true;
        }
    }
}
