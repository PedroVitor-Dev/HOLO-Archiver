using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Threading;

namespace HoloStudio
{
    /// <summary>
    /// Commands started from the Windows Explorer context menu. A compact progress window appears only when
    /// the work takes longer than a moment or needs an answer. Exit codes: 0 done, 1 failed, 2 cancelled.
    /// Automation can answer a name conflict with --on-conflict keep-both|cancel and skip every window with --quiet.
    /// </summary>
    internal sealed class Explorer
    {
        internal const string Pack = "--explorer-pack";
        internal const string PackWithOptions = "--explorer-pack-options";
        internal const string ExtractHere = "--explorer-extract-here";
        internal const string ExtractTo = "--explorer-extract-to";
        internal const string Mount = "--explorer-mount";
        internal const string ExtractFree = "--explorer-extract-free";
        private const string LegacyExtract = "--explorer-extract";

        private readonly Application application;
        private readonly Engine engine;
        private readonly string mode, path;
        private readonly bool? keepBoth;
        private readonly bool quiet;
        /// <summary>Automation confirms deleting the .holo during the extraction with --yes.</summary>
        private readonly bool confirmed;
        private readonly List<string> items;
        private Window window;
        private TextBlock heading, detail, message;
        private FrameworkElement meterPanel;
        private ProgressMeter meter;
        private Button primary, secondary;
        private DispatcherTimer showTimer;
        private TaskCompletionSource<int> answer;
        private bool working = true, closing, finished;

        internal static bool IsPack(string argument)
        {
            return argument == Pack || argument == PackWithOptions;
        }

        internal static bool Handles(string argument)
        {
            return IsPack(argument) || argument == ExtractHere || argument == ExtractTo || argument == Mount
                || argument == ExtractFree
                || argument == LegacyExtract;
        }

        internal static int Run(Application application, Engine engine, string[] args, List<string> items)
        {
            bool? keepBoth = null;
            bool quiet = false, confirmed = false;
            for (int i = 2; i < args.Length; i++) {
                if (args[i] == "--quiet") {
                    quiet = true;
                } else if (args[i] == "--yes") {
                    confirmed = true;
                } else if (args[i] == "--on-conflict" && i + 1 < args.Length) {
                    keepBoth = args[i + 1] == "keep-both" ? true : args[i + 1] == "cancel" ? (bool?)false : null;
                    i++;
                }
            }
            string mode = args[0] == LegacyExtract ? ExtractTo : args[0];
            var task = new Explorer(application, engine, mode, args[1], keepBoth, quiet, confirmed, items);
            application.ShutdownMode = ShutdownMode.OnExplicitShutdown;
            application.Dispatcher.BeginInvoke(new Action(task.Start));
            return application.Run();
        }

        private Explorer(Application application, Engine engine, string mode, string path, bool? keepBoth, bool quiet,
            bool confirmed, List<string> items)
        {
            this.quiet = quiet;
            this.confirmed = confirmed;
            this.items = items;
            this.application = application;
            this.engine = engine;
            this.mode = mode;
            this.path = path;
            this.keepBoth = keepBoth;
        }

        private async void Start()
        {
            window = Theme.LoadWindow("TaskWindow.xaml");
            heading = Prompt.Find<TextBlock>(window, "Heading");
            detail = Prompt.Find<TextBlock>(window, "Detail");
            message = Prompt.Find<TextBlock>(window, "Message");
            meterPanel = Prompt.Find<StackPanel>(window, "Meter");
            meter = new ProgressMeter(Prompt.Find<ProgressBar>(window, "Progress"), Prompt.Find<TextBlock>(window, "Percent"),
                Prompt.Find<TextBlock>(window, "Stats"));
            primary = Prompt.Find<Button>(window, "Primary");
            secondary = Prompt.Find<Button>(window, "Secondary");
            primary.Click += (sender, args) => {
                if (answer != null) answer.TrySetResult(0);
                else if (working) engine.Cancel();
            };
            secondary.Click += (sender, args) => {
                if (answer != null) answer.TrySetResult(1);
            };
            window.Closing += (sender, args) => {
                if (finished)
                    return;
                if (answer != null) {
                    // Closing the window answers the open question as "cancel"; the flow resumes after the close.
                    closing = true;
                    TaskCompletionSource<int> pending = answer;
                    window.Dispatcher.BeginInvoke(new Action(() => pending.TrySetResult(-1)));
                } else if (working) {
                    args.Cancel = true;
                    engine.Cancel();
                }
            };
            showTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(450) };
            showTimer.Tick += (sender, args) => Reveal();
            if (!quiet)
                showTimer.Start();

            int code = 0;
            Exception failure = null;
            try {
                string full = Path.GetFullPath(path);
                if ((await engine.Read("studio-protocol")).Trim() != "3")
                    throw new IOException("A versão do motor HOLO é incompatível com o Studio. Reinstale o HOLO Studio.");
                if (IsPack(mode)) await Compress(items ?? new List<string> { full });
                else if (mode == Mount) await MountDrive(full);
                else if (mode == ExtractFree) await ExtractFreeingSpace(full);
                else if (mode == ExtractTo) await ExtractToFolder(full);
                else await ExtractHereAsync(full);
            } catch (OperationCanceledException) {
                code = 2;
            } catch (Exception error) {
                failure = error;
                code = 1;
            }
            working = false;
            // An extraction the user is watching ends on a full meter instead of vanishing mid-way.
            if (code == 0 && window.IsVisible && !IsPack(mode) && mode != Mount) {
                primary.Content = "Concluído";
                primary.IsEnabled = false;
                await meter.Complete();
            }
            if (failure != null && !quiet) {
                bool archive = !IsPack(mode) && File.Exists(path) && string.Equals(Path.GetExtension(path), ".holo", StringComparison.OrdinalIgnoreCase)
                    && !Consume.Pending(path);
                string text = failure is System.ComponentModel.Win32Exception
                    ? "Não foi possível iniciar o motor HOLO (holo.exe). " + failure.Message : Studio.Clean(failure.Message);
                int choice = await Ask("Não foi possível concluir", text, "Fechar", archive ? "Abrir no HOLO Studio" : null, true);
                if (choice == 1)
                    Process.Start(Process.GetCurrentProcess().MainModule.FileName, "--open \"" + Path.GetFullPath(path) + "\"");
            }
            finished = true;
            showTimer.Stop();
            if (!closing)
                window.Close();
            application.Shutdown(code);
        }

        private void Reveal()
        {
            showTimer.Stop();
            if (!window.IsVisible)
                window.Show();
        }

        private Task<int> Ask(string title, string text, string first, string second, bool error = false)
        {
            answer = new TaskCompletionSource<int>();
            meterPanel.Visibility = Visibility.Collapsed;
            heading.Text = title;
            message.Text = text;
            message.Visibility = Visibility.Visible;
            if (error)
                message.SetResourceReference(TextBlock.ForegroundProperty, "B.Danger");
            primary.Content = first;
            primary.Style = (Style)Theme.Resource("Primary");
            primary.IsDefault = true;
            secondary.Content = second;
            secondary.Visibility = second == null ? Visibility.Collapsed : Visibility.Visible;
            Reveal();
            window.Activate();
            return answer.Task;
        }

        private static string Archive(string full)
        {
            if (!File.Exists(full))
                throw new IOException("O arquivo não existe mais: " + full);
            if (!string.Equals(Path.GetExtension(full), ".holo", StringComparison.OrdinalIgnoreCase) && !ExternalArchive.Is(full))
                throw new IOException("Selecione um arquivo compactado para extrair.");
            return full;
        }

        private static string ParentOf(string full)
        {
            string parent = Path.GetDirectoryName(full.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar));
            if (string.IsNullOrEmpty(parent))
                throw new IOException("Selecione um arquivo ou uma pasta fora da raiz da unidade.");
            return parent;
        }

        private async Task Compress(List<string> paths)
        {
            var sources = new List<string>();
            foreach (string path in paths) {
                string source = path.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
                if (!Files.Exists(source))
                    throw new IOException("O item não existe mais: " + source);
                sources.Add(source);
            }
            string parent = ParentOf(sources[0]);
            string stem = sources.Count == 1 ? Files.ArchiveStem(sources[0]) : Path.GetFileName(parent);
            string target = Files.Unique(parent, (string.IsNullOrEmpty(stem) ? "Arquivos" : stem) + ".holo", true);
            var request = new CompressRequest { Source = sources[0], Sources = sources, Target = target };
            if (mode == PackWithOptions) {
                if (quiet)
                    throw new OperationCanceledException();
                showTimer.Stop();
                request = CompressDialog.Show(null, sources[0], sources, target);
                if (request == null)
                    throw new OperationCanceledException();
                showTimer.Start();
            }
            window.Title = "Compactar com HOLO";
            heading.Text = sources.Count == 1 ? "Compactando “" + Path.GetFileName(sources[0]) + "”"
                : "Compactando " + sources.Count + " itens";
            detail.Text = "Criando " + Path.GetFileName(request.Target);
            await Files.WriteNew(engine, request.Target, request.Arguments, false);
        }

        /// <summary>
        /// Keeps the archive mounted while a small window shows the drive. Closing the window or choosing
        /// Desmontar unmounts it. With --quiet the drive is checked and unmounted at once, for automation.
        /// </summary>
        private async Task MountDrive(string full)
        {
            if (!File.Exists(full))
                throw new IOException("O arquivo não existe mais: " + full);
            if (!string.Equals(Path.GetExtension(full), ".holo", StringComparison.OrdinalIgnoreCase))
                throw new IOException("Selecione um arquivo .holo para montar.");
            string name = Path.GetFileName(full);
            window.Title = "Montar com HOLO";
            heading.Text = "Montando “" + name + "”";
            detail.Text = "Como unidade somente leitura";
            if (!MountSession.WinFspInstalled) {
                if (quiet)
                    throw new IOException("O WinFsp não está instalado.");
                int choice = await Ask("Instale o WinFsp para montar arquivos",
                    "O HOLO usa o WinFsp, gratuito e de código aberto, para mostrar um .holo como uma unidade do Windows. "
                    + "A instalação é feita uma vez e pede permissão de administrador.",
                    "Baixar o WinFsp", "Cancelar");
                if (choice == 0)
                    Shell.OpenDocument(MountSession.WinFspPage);
                throw new OperationCanceledException();
            }
            string holo = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "holo.exe");
            using (MountSession session = await MountSession.Start(holo, full)) {
                if (quiet) {
                    if (!Directory.Exists(session.Root))
                        throw new IOException("A unidade " + session.Drive + " não respondeu.");
                    return;
                }
                session.Ended += () => window.Dispatcher.BeginInvoke(new Action(() => {
                    if (answer != null)
                        answer.TrySetResult(-2);
                }));
                Shell.OpenFolder(session.Root);
                detail.Text = "Somente leitura. Ao terminar, desmonte para liberar a letra " + session.Drive + ".";
                while (true) {
                    int choice = await Ask("“" + name + "” está montado como " + session.Drive,
                        "Abra, assista e copie os arquivos direto da unidade, sem extrair. O .holo não é alterado.",
                        "Abrir " + session.Drive, "Desmontar");
                    answer = null;
                    if (choice == -2)
                        throw new IOException("A unidade " + session.Drive + " foi desmontada porque o motor HOLO parou.");
                    if (choice != 0)
                        break;
                    Shell.OpenFolder(session.Root);
                }
            }
        }

        private async Task ExtractToFolder(string full)
        {
            string archive = Archive(full);
            string parent = ParentOf(archive);
            string target = Files.Unique(parent, Files.FolderStem(archive), false);
            window.Title = "Extrair com HOLO";
            heading.Text = "Extraindo “" + Path.GetFileName(archive) + "”";
            detail.Text = "Para a pasta nova “" + Path.GetFileName(target) + "”";
            if (!ExternalArchive.Is(archive) && await ExtractIfShort(archive, target))
                return;
            meter.ArchiveBytes = ExternalArchive.Is(archive);
            meter.Reset("Preparando…");
            if (ExternalArchive.Is(archive))
                await ExternalArchive.ExtractNew(engine, archive, target, meter.Reporter);
            else
                await Files.WriteNew(engine, target, staging => Paths.Reader("unpack-dir", archive, staging), true,
                    meter.Reporter);
        }

        /// <summary>
        /// Continues an interrupted extraction that frees space, or, when keeping the .holo does not fit on the
        /// disk, offers to extract while deleting it. True when this extracted the archive.
        /// </summary>
        private async Task<bool> ExtractIfShort(string archive, string target)
        {
            if (Consume.Pending(archive)) {
                await RunFreeingSpace(archive, null);
                return true;
            }
            SpacePlan plan = await SpacePlan.Read(engine, archive, target);
            if (plan == null || plan.KeepFits)
                return false;
            string free = plan.Free.HasValue ? Consume.Size(plan.Free.Value) : "?";
            if (!plan.ConsumeFits)
                throw new IOException("Falta espaço no disco: os arquivos extraídos ocupam " + Consume.Size(plan.Keep) + " e há " + free
                    + " livres. Mesmo apagando o .holo durante a extração, seriam necessários "
                    + Consume.Size(plan.Consume + plan.Reserve) + ", com a folga de " + Consume.Size(plan.Reserve)
                    + " que o HOLO deixa para o sistema.");
            if (!confirmed) {
                if (quiet)
                    throw new IOException("Não há espaço para manter o .holo e os arquivos extraídos.");
                int choice = await Ask("Não há espaço para manter o .holo",
                    "Os arquivos extraídos ocupam " + Consume.Size(plan.Keep) + " e, com a folga de " + Consume.Size(plan.Reserve)
                    + " que o HOLO deixa para o sistema, não cabem nos " + free + " livres. O HOLO pode extrair "
                    + "apagando o “" + Path.GetFileName(archive) + "” aos poucos, na pasta nova “" + Path.GetFileName(target)
                    + "”: assim bastam " + Consume.Size(plan.Consume) + ". Depois disso, o .holo deixa de existir.",
                    "Extrair liberando espaço", "Cancelar");
                if (choice != 0)
                    throw new OperationCanceledException();
                ShowProgress();
            }
            await RunFreeingSpace(archive, target);
            return true;
        }

        /// <summary>"Extrair liberando espaço": into a new folder named after the .holo, after a confirmation.</summary>
        private async Task ExtractFreeingSpace(string full)
        {
            string archive = Archive(full);
            if (ExternalArchive.Is(archive))
                throw new IOException("A extração que libera espaço funciona com arquivos .holo.");
            window.Title = "Extrair liberando espaço";
            heading.Text = "Extraindo “" + Path.GetFileName(archive) + "”";
            if (Consume.Pending(archive)) {
                await RunFreeingSpace(archive, null);
                return;
            }
            string target = Files.Unique(ParentOf(archive), Files.FolderStem(archive), false);
            SpacePlan plan = await SpacePlan.Read(engine, archive, target);
            if (plan != null && !plan.ConsumeFits)
                throw new IOException("Falta espaço no disco: mesmo apagando o .holo durante a extração, são necessários "
                    + Consume.Size(plan.Consume + plan.Reserve) + " livres, e há "
                    + (plan.Free.HasValue ? Consume.Size(plan.Free.Value) : "?") + ".");
            if (!confirmed) {
                if (quiet)
                    throw new IOException("Confirme com --yes a extração que apaga o .holo.");
                int choice = await Ask("Extrair e apagar o .holo aos poucos?",
                    "O “" + Path.GetFileName(archive) + "” será apagado à medida que os arquivos forem extraídos para a pasta nova “"
                    + Path.GetFileName(target) + "”. " + (plan == null ? "" : "O disco precisa de " + Consume.Size(plan.Consume)
                    + " livres em vez de " + Consume.Size(plan.Keep) + ". ")
                    + "Se precisar do .holo depois, guarde uma cópia em outro lugar antes.",
                    "Extrair e apagar", "Cancelar");
                if (choice != 0)
                    throw new OperationCanceledException();
                ShowProgress();
            }
            await RunFreeingSpace(archive, target);
        }

        /// <summary>Runs or continues the extraction; a null target continues the pending one.</summary>
        private async Task RunFreeingSpace(string archive, string target)
        {
            window.Title = "Extrair liberando espaço";
            heading.Text = (target == null ? "Continuando a extração de “" : "Extraindo “") + Path.GetFileName(archive) + "”";
            detail.Text = "O .holo diminui à medida que os arquivos ficam prontos.";
            meter.ArchiveBytes = false;
            meter.Reset(target == null ? "Continuando…" : "Verificando o .holo…");
            bool paused = false;
            try {
                await Consume.Run(engine, archive, target, meter.Reporter);
            } catch (OperationCanceledException) {
                paused = true;
            }
            if (!paused)
                return;
            if (!quiet && Consume.Pending(archive))
                await Ask("Extração pausada",
                    "Os arquivos já extraídos estão guardados, e a parte do .holo que falta continua no disco. Para terminar, "
                    + "escolha de novo HOLO → Extrair liberando espaço: a extração continua de onde parou.", "OK", null);
            throw new OperationCanceledException();
        }

        /// <summary>Back from a question to the progress view, with Cancelar.</summary>
        private void ShowProgress()
        {
            answer = null;
            primary.ClearValue(FrameworkElement.StyleProperty);
            primary.IsDefault = false;
            primary.Content = "Cancelar";
            secondary.Visibility = Visibility.Collapsed;
            message.Visibility = Visibility.Collapsed;
            meterPanel.Visibility = Visibility.Visible;
        }

        /// <summary>Asks once whether to keep both when the name is taken; the answer can come from automation.</summary>
        private async Task<bool> KeepBoth(string parent, string name, bool file)
        {
            if (!Files.Exists(Path.Combine(parent, name)))
                return true;
            bool keep = keepBoth.HasValue ? keepBoth.Value
                : quiet ? false
                : await Ask("Já existe “" + name + "” nesta pasta",
                    "O HOLO não substitui arquivos. O item extraído pode receber um nome numerado, como “"
                    + Path.GetFileName(Files.Unique(parent, name, file)) + "”.",
                    "Manter os dois", "Cancelar") == 0;
            if (!keep)
                return false;
            ShowProgress();
            return true;
        }

        /// <summary>
        /// An external archive with a single top-level item places that item next to the archive; anything else goes into a folder
        /// named after the archive, so the folder never fills with loose files.
        /// </summary>
        private async Task ExtractExternalHere(string archive, string parent)
        {
            string staging = Files.CreateStaging(parent);
            try {
                string output = Path.Combine(staging, "output");
                meter.ArchiveBytes = true;
                meter.Reset("Preparando…");
                await ExternalArchive.Extract(engine, archive, output, meter.Reporter);
                string[] top = Directory.GetFileSystemEntries(output);
                bool single = top.Length == 1;
                string produced = single ? top[0] : output;
                bool file = single && File.Exists(produced);
                string name = single ? Path.GetFileName(produced) : Files.FolderStem(archive);
                if (!await KeepBoth(parent, name, file))
                    throw new OperationCanceledException();
                heading.Text = "Extraindo “" + Path.GetFileName(archive) + "”";
                string target = Files.Unique(parent, name, file);
                if (file) File.Move(produced, target);
                else Directory.Move(produced, target);
            } finally { Files.DeleteStaging(staging); }
        }

        /// <summary>
        /// A folder archive comes back as a folder named after the .holo; a single-file archive puts its file next
        /// to the .holo. A name that is already taken is never replaced: the user keeps both or cancels.
        /// </summary>
        private async Task ExtractHereAsync(string full)
        {
            string archive = Archive(full);
            string parent = ParentOf(archive);
            window.Title = "Extrair com HOLO";
            heading.Text = "Extraindo “" + Path.GetFileName(archive) + "”";
            detail.Text = "Nesta pasta: " + parent;
            if (ExternalArchive.Is(archive)) {
                await ExtractExternalHere(archive, parent);
                return;
            }
            if (await ExtractIfShort(archive, Files.Unique(parent, Files.FolderStem(archive), false)))
                return;
            ArchiveIndex index = ArchiveIndex.Parse(archive, await engine.Read(Paths.Reader("list", archive, "--long")));
            bool folder = index.FolderSource;
            string name = folder ? Files.FolderStem(archive) : index.Children[""][0].Name;
            if (!await KeepBoth(parent, name, !folder))
                throw new OperationCanceledException();
            heading.Text = "Extraindo “" + Path.GetFileName(archive) + "”";
            string staging = Files.CreateStaging(parent);
            try {
                string output = Path.Combine(staging, "output");
                meter.ArchiveBytes = false;
                meter.Reset("Preparando…");
                await engine.Read(meter.Reporter, Paths.Reader("unpack-dir", archive, output));
                string produced = folder ? output : Path.Combine(output, name);
                string target = Files.Unique(parent, name, !folder);
                if (folder) Directory.Move(produced, target);
                else File.Move(produced, target);
            } finally { Files.DeleteStaging(staging); }
        }
    }
}
