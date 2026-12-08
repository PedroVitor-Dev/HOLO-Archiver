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
                    throw new IOException(L.T("A versão do motor HOLO é incompatível com o Studio. Reinstale o HOLO Studio."));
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
                primary.Content = L.T("Concluído");
                primary.IsEnabled = false;
                await meter.Complete();
            }
            if (failure != null && !quiet) {
                bool archive = !IsPack(mode) && File.Exists(path) && string.Equals(Path.GetExtension(path), ".holo", StringComparison.OrdinalIgnoreCase)
                    && !Consume.Pending(path);
                string text = failure is System.ComponentModel.Win32Exception
                    ? L.F("Não foi possível iniciar o motor HOLO (holo.exe). {0}", failure.Message) : Studio.Clean(failure.Message);
                int choice = await Ask(L.T("Não foi possível concluir"), text, L.T("Fechar"), archive ? L.T("Abrir no HOLO Studio") : null, true);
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
                throw new IOException(L.F("O arquivo não existe mais: {0}", full));
            if (!string.Equals(Path.GetExtension(full), ".holo", StringComparison.OrdinalIgnoreCase) && !ExternalArchive.Is(full))
                throw new IOException(L.T("Selecione um arquivo compactado para extrair."));
            return full;
        }

        private static string ParentOf(string full)
        {
            string parent = Path.GetDirectoryName(full.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar));
            if (string.IsNullOrEmpty(parent))
                throw new IOException(L.T("Selecione um arquivo ou uma pasta fora da raiz da unidade."));
            return parent;
        }

        private async Task Compress(List<string> paths)
        {
            var sources = new List<string>();
            foreach (string path in paths) {
                string source = path.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
                if (!Files.Exists(source))
                    throw new IOException(L.F("O item não existe mais: {0}", source));
                sources.Add(source);
            }
            string parent = ParentOf(sources[0]);
            string stem = sources.Count == 1 ? Files.ArchiveStem(sources[0]) : Path.GetFileName(parent);
            string target = Files.Unique(parent, (string.IsNullOrEmpty(stem) ? L.T("Arquivos") : stem) + ".holo", true);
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
            window.Title = L.T("Compactar com HOLO");
            heading.Text = sources.Count == 1 ? L.F("Compactando “{0}”", Path.GetFileName(sources[0]))
                : L.F("Compactando {0} itens", sources.Count);
            detail.Text = L.F("Criando {0}", Path.GetFileName(request.Target));
            await Files.WriteNew(engine, request.Target, request.Arguments, false);
        }

        /// <summary>
        /// Keeps the archive mounted while a small window shows the drive. Closing the window or choosing
        /// Desmontar unmounts it. With --quiet the drive is checked and unmounted at once, for automation.
        /// </summary>
        private async Task MountDrive(string full)
        {
            if (!File.Exists(full))
                throw new IOException(L.F("O arquivo não existe mais: {0}", full));
            if (!string.Equals(Path.GetExtension(full), ".holo", StringComparison.OrdinalIgnoreCase))
                throw new IOException(L.T("Selecione um arquivo .holo para montar."));
            string name = Path.GetFileName(full);
            window.Title = L.T("Montar com HOLO");
            heading.Text = L.F("Montando “{0}”", name);
            detail.Text = L.T("Como unidade somente leitura");
            if (!MountSession.WinFspInstalled) {
                if (quiet)
                    throw new IOException(L.T("O WinFsp não está instalado."));
                int choice = await Ask(L.T("Instale o WinFsp para montar arquivos"),
                    L.T("O HOLO usa o WinFsp, gratuito e de código aberto, para mostrar um .holo como uma unidade do Windows. A instalação é feita uma vez e pede permissão de administrador."),
                    L.T("Baixar o WinFsp"), L.T("Cancelar"));
                if (choice == 0)
                    Shell.OpenDocument(MountSession.WinFspPage);
                throw new OperationCanceledException();
            }
            string holo = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "holo.exe");
            using (MountSession session = await MountSession.Start(holo, full)) {
                if (quiet) {
                    if (!Directory.Exists(session.Root))
                        throw new IOException(L.F("A unidade {0} não respondeu.", session.Drive));
                    return;
                }
                session.Ended += () => window.Dispatcher.BeginInvoke(new Action(() => {
                    if (answer != null)
                        answer.TrySetResult(-2);
                }));
                Shell.OpenFolder(session.Root);
                detail.Text = L.F("Somente leitura. Ao terminar, desmonte para liberar a letra {0}.", session.Drive);
                while (true) {
                    int choice = await Ask(L.F("“{0}” está montado como {1}", name, session.Drive),
                        L.T("Abra, assista e copie os arquivos direto da unidade, sem extrair. O .holo não é alterado."),
                        L.F("Abrir {0}", session.Drive), L.T("Desmontar"));
                    answer = null;
                    if (choice == -2)
                        throw new IOException(L.F("A unidade {0} foi desmontada porque o motor HOLO parou.", session.Drive));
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
            window.Title = L.T("Extrair com HOLO");
            heading.Text = L.F("Extraindo “{0}”", Path.GetFileName(archive));
            detail.Text = L.F("Para a pasta nova “{0}”", Path.GetFileName(target));
            if (!ExternalArchive.Is(archive) && await ExtractIfShort(archive, target))
                return;
            meter.ArchiveBytes = ExternalArchive.Is(archive);
            meter.Reset(L.T("Preparando…"));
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
                throw new IOException(L.F("Falta espaço no disco: os arquivos extraídos ocupam {0} e há {1} livres. Mesmo apagando o .holo durante a extração, seriam necessários {2}, com a folga de {3} que o HOLO deixa para o sistema.",
                    Consume.Size(plan.Keep), free, Consume.Size(plan.Consume + plan.Reserve), Consume.Size(plan.Reserve)));
            if (!confirmed) {
                if (quiet)
                    throw new IOException(L.T("Não há espaço para manter o .holo e os arquivos extraídos."));
                int choice = await Ask(L.T("Não há espaço para manter o .holo"),
                    L.F("Os arquivos extraídos ocupam {0} e, com a folga de {1} que o HOLO deixa para o sistema, não cabem nos {2} livres. O HOLO pode extrair apagando o “{3}” aos poucos, na pasta nova “{4}”: assim bastam {5}. Depois disso, o .holo deixa de existir.",
                        Consume.Size(plan.Keep), Consume.Size(plan.Reserve), free, Path.GetFileName(archive), Path.GetFileName(target), Consume.Size(plan.Consume)),
                    L.T("Extrair liberando espaço"), L.T("Cancelar"));
                if (choice != 0)
                    throw new OperationCanceledException();
                ShowProgress();
            }
            await RunFreeingSpace(archive, target);
            return true;
        }

        /// <summary>L.T("Extrair liberando espaço"): into a new folder named after the .holo, after a confirmation.</summary>
        private async Task ExtractFreeingSpace(string full)
        {
            string archive = Archive(full);
            if (ExternalArchive.Is(archive))
                throw new IOException(L.T("A extração que libera espaço funciona com arquivos .holo."));
            window.Title = L.T("Extrair liberando espaço");
            heading.Text = L.F("Extraindo “{0}”", Path.GetFileName(archive));
            if (Consume.Pending(archive)) {
                await RunFreeingSpace(archive, null);
                return;
            }
            string target = Files.Unique(ParentOf(archive), Files.FolderStem(archive), false);
            SpacePlan plan = await SpacePlan.Read(engine, archive, target);
            if (plan != null && !plan.ConsumeFits)
                throw new IOException(L.F("Falta espaço no disco: mesmo apagando o .holo durante a extração, são necessários {0} livres, e há {1}.",
                    Consume.Size(plan.Consume + plan.Reserve), plan.Free.HasValue ? Consume.Size(plan.Free.Value) : "?"));
            if (!confirmed) {
                if (quiet)
                    throw new IOException(L.T("Confirme com --yes a extração que apaga o .holo."));
                int choice = await Ask(L.T("Extrair e apagar o .holo aos poucos?"),
                    L.F("O “{0}” será apagado à medida que os arquivos forem extraídos para a pasta nova “{1}”.", Path.GetFileName(archive), Path.GetFileName(target))
                    + (plan == null ? "" : " " + L.F("O disco precisa de {0} livres em vez de {1}.", Consume.Size(plan.Consume), Consume.Size(plan.Keep)))
                    + " " + L.T("Se precisar do .holo depois, guarde uma cópia em outro lugar antes."),
                    L.T("Extrair e apagar"), L.T("Cancelar"));
                if (choice != 0)
                    throw new OperationCanceledException();
                ShowProgress();
            }
            await RunFreeingSpace(archive, target);
        }

        /// <summary>Runs or continues the extraction; a null target continues the pending one.</summary>
        private async Task RunFreeingSpace(string archive, string target)
        {
            window.Title = L.T("Extrair liberando espaço");
            heading.Text = L.F(target == null ? "Continuando a extração de “{0}”" : "Extraindo “{0}”", Path.GetFileName(archive));
            detail.Text = L.T("O .holo diminui à medida que os arquivos ficam prontos.");
            meter.ArchiveBytes = false;
            meter.Reset(target == null ? L.T("Continuando…") : L.T("Verificando o .holo…"));
            bool paused = false;
            try {
                await Consume.Run(engine, archive, target, meter.Reporter);
            } catch (OperationCanceledException) {
                paused = true;
            }
            if (!paused)
                return;
            if (!quiet && Consume.Pending(archive))
                await Ask(L.T("Extração pausada"),
                    L.T("Os arquivos já extraídos estão guardados, e a parte do .holo que falta continua no disco. Para terminar, escolha de novo HOLO → Extrair liberando espaço: a extração continua de onde parou."), L.T("OK"), null);
            throw new OperationCanceledException();
        }

        /// <summary>Back from a question to the progress view, with Cancelar.</summary>
        private void ShowProgress()
        {
            answer = null;
            primary.ClearValue(FrameworkElement.StyleProperty);
            primary.IsDefault = false;
            primary.Content = L.T("Cancelar");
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
                : await Ask(L.F("Já existe “{0}” nesta pasta", name),
                    L.F("O HOLO não substitui arquivos. O item extraído pode receber um nome numerado, como “{0}”.", Path.GetFileName(Files.Unique(parent, name, file))),
                    L.T("Manter os dois"), L.T("Cancelar")) == 0;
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
                meter.Reset(L.T("Preparando…"));
                await ExternalArchive.Extract(engine, archive, output, meter.Reporter);
                string[] top = Directory.GetFileSystemEntries(output);
                bool single = top.Length == 1;
                string produced = single ? top[0] : output;
                bool file = single && File.Exists(produced);
                string name = single ? Path.GetFileName(produced) : Files.FolderStem(archive);
                if (!await KeepBoth(parent, name, file))
                    throw new OperationCanceledException();
                heading.Text = L.F("Extraindo “{0}”", Path.GetFileName(archive));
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
            window.Title = L.T("Extrair com HOLO");
            heading.Text = L.F("Extraindo “{0}”", Path.GetFileName(archive));
            detail.Text = L.F("Nesta pasta: {0}", parent);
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
            heading.Text = L.F("Extraindo “{0}”", Path.GetFileName(archive));
            string staging = Files.CreateStaging(parent);
            try {
                string output = Path.Combine(staging, "output");
                meter.ArchiveBytes = false;
                meter.Reset(L.T("Preparando…"));
                await engine.Read(meter.Reporter, Paths.Reader("unpack-dir", archive, output));
                string produced = folder ? output : Path.Combine(output, name);
                string target = Files.Unique(parent, name, !folder);
                if (folder) Directory.Move(produced, target);
                else File.Move(produced, target);
            } finally { Files.DeleteStaging(staging); }
        }
    }
}
