using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace HoloStudio
{
    internal sealed partial class Studio
    {
        private static readonly Task Done = Task.FromResult(0);

        // ---------------------------------------------------------------- wiring

        private void WireTools()
        {
            Tool("Compress", "ToolCompress", () => Compress(null));
            Tool("Extract", "ToolExtract", Extract);
            Tool("Verify", "ToolVerify", Verify);
            Tool("Heal", "ToolHeal", Heal);
            Tool("Salvage", "ToolSalvage", Salvage);
            Tool("View", "ToolView", View);
            Tool("Reverse", "ToolReverse", ReverseSelection);
            Tool("Recompile", "ToolRecompile", RecompileSelection);
            Tool("Mount", "ToolMount", ToggleMount);
            Tool("Index", "ToolIndex", Index);
            Tool("Dictionaries", "ToolDictionaries", Dictionaries);
            Find<Button>("WelcomeOpen").Click += async (sender, args) => await PickArchive();
            Find<Button>("WelcomeCompress").Click += async (sender, args) => await Compress(null);
            themeToggle.Click += (sender, args) => SetTheme(Theme.Dark ? ThemeMode.Light : ThemeMode.Dark);
        }

        private void Tool(string name, string control, Func<Task> action)
        {
            var button = Find<Button>(control);
            tools[name] = button;
            AutomationProperties.SetName(button, (string)button.Content);
            button.Click += async (sender, args) => await action();
        }

        private void WireMenu()
        {
            Command("Open", "MenuOpen", "G.Folder", "G.FolderLine", PickArchive);
            menu["Recent"] = Find<MenuItem>("MenuRecent");
            Command("Close", "MenuClose", null, null, () => { CloseArchive(); return Done; });
            Command("Reveal", "MenuReveal", null, null, () => {
                if (Archive != null)
                    Shell.Reveal(Archive.File);
                return Done;
            });
            Command("Exit", "MenuExit", null, null, () => { Window.Close(); return Done; });
            Command("Compress", "MenuCompress", "G.Tray", "G.ArrowIn", () => Compress(null));
            Command("Extract", "MenuExtract", "G.Tray", "G.ArrowOut", Extract);
            Command("ExtractFree", "MenuExtractFree", null, null, () => ExtractFreeingSpace(null, false));
            Command("Verify", "MenuVerify", "G.Shield", "G.ShieldCheck", Verify);
            Command("Heal", "MenuHeal", "G.Bandage", null, Heal);
            Command("Salvage", "MenuSalvage", "G.Buoy", "G.BuoyBands", Salvage);
            Command("View", "MenuView", "G.Eye", "G.Pupil", View);
            Command("Mount", "MenuMount", "G.Drive", "G.DriveLed", ToggleMount);
            Command("Search", "MenuSearch", "G.Search", "G.SearchHandle", () => {
                query.Focus();
                query.SelectAll();
                return Done;
            });
            Command("Index", "MenuIndex", "G.SparkleSmall", "G.Sparkle", Index);
            Command("SnapshotAdd", "MenuSnapshotAdd", null, null, PickSnapshotFolder);
            Command("Snapshots", "MenuSnapshots", null, null, ShowSnapshots);
            Command("Dictionaries", "MenuDictionaries", "G.Book", "G.BookLines", Dictionaries);
            Command("Reverse", "MenuReverse", "G.Search", "G.SearchHandle", PickReverseFile);
            Command("ReverseFolder", "MenuReverseFolder", null, null, PickReverseFolder);
            Command("Recompile", "MenuRecompile", "G.Code", "G.CodeLine", RecompileSelection);
            Command("MountOnOpen", "MenuMountOnOpen", null, null, () => {
                settings.MountOnOpen = !settings.MountOnOpen;
                Check("MountOnOpen", settings.MountOnOpen);
                settings.Save();
                return Done;
            });
            Check("MountOnOpen", settings.MountOnOpen);
            Command("ThemeSystem", "ThemeSystem", null, null, () => { SetTheme(ThemeMode.System); return Done; });
            Command("ThemeLight", "ThemeLight", null, null, () => { SetTheme(ThemeMode.Light); return Done; });
            Command("ThemeDark", "ThemeDark", null, null, () => { SetTheme(ThemeMode.Dark); return Done; });
            foreach (int percent in new[] { 100, 125, 150 }) {
                int value = percent;
                Command("Scale" + value, "Scale" + value, null, null, () => {
                    ApplyScale(value);
                    settings.Save();
                    return Done;
                });
            }
            Command("ShowTree", "MenuShowTree", null, null, () => {
                ShowTree(!settings.ShowTree);
                settings.Save();
                return Done;
            });
            Command("ShowDetails", "MenuShowDetails", null, null, () => {
                ShowDetails(!settings.ShowDetails);
                settings.Save();
                return Done;
            });
            Command("Refresh", "MenuRefresh", null, null, Reload);
            Command("Docs", "MenuDocs", null, null, () => { OpenManual(); return Done; });
            Command("GitHub", "MenuGitHub", null, null, () => { Shell.OpenDocument(Updater.Project); return Done; });
            Command("Updates", "MenuUpdates", null, null, () => CheckForUpdates(true));
            Command("AutoUpdates", "MenuAutoUpdates", null, null, () => {
                settings.CheckUpdates = !settings.CheckUpdates;
                Check("AutoUpdates", settings.CheckUpdates);
                settings.Save();
                return Done;
            });
            Check("AutoUpdates", settings.CheckUpdates);
            Find<System.Windows.Documents.Hyperlink>("WelcomeGitHub").RequestNavigate += (sender, args) => {
                Shell.OpenDocument(args.Uri.AbsoluteUri);
                args.Handled = true;
            };
            Command("About", "MenuAbout", "G.Circle", "G.InfoMark", About);
        }

        private void Command(string name, string control, string line, string accent, Func<Task> action)
        {
            var item = Find<MenuItem>(control);
            menu[name] = item;
            if (line != null || accent != null)
                item.Icon = Theme.MenuGlyph(line, accent);
            item.Click += async (sender, args) => await action();
        }

        private IEnumerable<Control> ContextItems()
        {
            List<Item> selected = Selected();
            Item single = selected.Count == 1 ? selected[0] : null;
            var entries = new List<Control>();
            if (single != null && single.IsDirectory && !single.IsHit)
                entries.Add(Entry("Abrir pasta", "G.Folder", null, () => Activate(single)));
            if (single != null && !single.IsDirectory)
                entries.Add(Entry("Ver prévia", "G.Eye", "G.Pupil", View));
            if (single != null && !single.IsDirectory && Archive != null && !Archive.External) {
                entries.Add(Entry("Análise avançada…", "G.Search", "G.SearchHandle", () => ReverseEntry(single)));
                entries.Add(Entry("Recompilar programa…", "G.Code", "G.CodeLine", () => OpenRecompile(single)));
            }
            if (single != null && single.IsHit)
                entries.Add(Entry("Mostrar na pasta", "G.Folder", "G.FolderLine", () => {
                    Navigate(Parent(single.Path), single.Path);
                    return Done;
                }));
            entries.Add(Entry(selected.Count == 1 ? "Extrair para…" : "Extrair seleção para…", "G.Tray", "G.ArrowOut", Extract));
            entries.Add(new Separator());
            entries.Add(Entry("Copiar caminho no arquivo", null, null, () => {
                Copy(string.Join(Environment.NewLine, selected.Select(item => item.Path)));
                return Done;
            }));
            if (single != null && single.Hash != null)
                entries.Add(Entry("Copiar BLAKE3", null, null, () => { Copy(single.Hash); return Done; }));
            return entries;
        }

        private static MenuItem Entry(string header, string line, string accent, Func<Task> action)
        {
            var item = new MenuItem { Header = header };
            if (line != null || accent != null)
                item.Icon = Theme.MenuGlyph(line, accent);
            item.Click += async (sender, args) => await action();
            return item;
        }

        private void Copy(string text)
        {
            try {
                Clipboard.SetText(text);
                SetStatus("Copiado para a área de transferência.", Tone.Success);
            } catch (System.Runtime.InteropServices.COMException) {
                SetStatus("A área de transferência está ocupada. Tente de novo.", Tone.Warning);
            }
        }

        // ---------------------------------------------------------------- commands

        /// <summary>Mounts the open archive as a read-only drive, or unmounts the drive in use.</summary>
        internal async Task ToggleMount()
        {
            if (mounted != null) {
                Unmount(true);
                return;
            }
            if (busy || Archive == null || Archive.External)
                return;
            if (!MountSession.WinFspInstalled) {
                if (Unattended) {
                    SetStatus("O WinFsp não está instalado.", Tone.Warning);
                    return;
                }
                int choice = Prompt.Show(Window, PromptKind.Info, "Instale o WinFsp para montar arquivos",
                    "O HOLO usa o WinFsp, gratuito e de código aberto, para mostrar um .holo como uma unidade do Windows. "
                    + "A instalação é feita uma vez e pede permissão de administrador.", null,
                    "Baixar o WinFsp", "Agora não");
                if (choice == 0)
                    Shell.OpenDocument(MountSession.WinFspPage);
                return;
            }
            string archive = Archive.File, name = Path.GetFileName(archive);
            MountSession session = null;
            if (!await Operate("Montando " + name + " como unidade…", async () => {
                session = await MountSession.Start(engine.Executable, archive);
            }))
                return;
            mounted = session;
            session.Ended += () => Window.Dispatcher.BeginInvoke(new Action(() => {
                if (mounted != session)
                    return;
                mounted = null;
                UpdateMount();
                SetStatus("A unidade " + session.Drive + " foi desmontada.", Tone.Warning);
            }));
            UpdateMount();
            SetStatus(name + " está montado como " + session.Drive + ", somente leitura. Clique em Desmontar ao terminar.",
                Tone.Success);
            if (!Unattended)
                Shell.OpenFolder(session.Root);
        }

        internal void Unmount(bool report)
        {
            MountSession session = mounted;
            if (session == null)
                return;
            mounted = null;
            session.Dispose();
            UpdateMount();
            if (report)
                SetStatus("Unidade " + session.Drive + " desmontada.", Tone.Neutral);
        }

        internal string MountedDrive { get { return mounted == null ? null : mounted.Drive; } }

        private void UpdateMount()
        {
            Button button;
            if (tools.TryGetValue("Mount", out button)) {
                button.Content = mounted == null ? "Montar" : "Desmontar";
                AutomationProperties.SetName(button, (string)button.Content);
                button.ToolTip = mounted == null ? "Abrir o .holo como uma unidade do Windows, somente leitura (Ctrl+M)"
                    : "Desmontar a unidade " + mounted.Drive + " (Ctrl+M)";
            }
            MenuItem item;
            if (menu.TryGetValue("Mount", out item))
                item.Header = mounted == null ? "_Montar como unidade" : "Des_montar " + mounted.Drive;
            SetActionState();
        }

        private async Task PickArchive()
        {
            if (busy)
                return;
            var dialog = new OpenFileDialog {
                Filter = "Arquivos compactados|" + ExternalArchive.Filter + "|Todos os arquivos|*.*",
                CheckFileExists = true, Title = "Abrir arquivo compactado"
            };
            if (dialog.ShowDialog(Window) != true)
                return;
            await OpenArchive(dialog.FileName);
        }

        internal async Task Compress(string source)
        {
            if (busy)
                return;
            CompressRequest request = CompressDialog.Show(Window, source);
            if (request != null)
                await PackArchive(request);
        }

        internal async Task<bool> PackArchive(CompressRequest request)
        {
            string result = null;
            bool written = await Operate("Compactando " + Path.GetFileName(request.Source.TrimEnd('\\')) + "…", async () => {
                await CheckProtocol();
                result = await Files.WriteNew(engine, request.Target, request.Arguments, false);
            });
            if (!written || closeRequested || !await OpenArchive(request.Target))
                return false;
            report = result.Trim();
            reportTitle = "RESUMO DA COMPACTAÇÃO";
            UpdateDetails();
            ulong original = PackField(result, "Original"), stored = PackField(result, "Archive");
            SetStatus("Arquivo criado: " + Format.Bytes(original) + " → " + Format.Bytes(stored)
                + " (" + Format.Percent(stored, original) + " do original, com proteção).", Tone.Success);
            return true;
        }

        private static ulong PackField(string text, string label)
        {
            Match match = Regex.Match(text ?? "", Regex.Escape(label) + @": (\d+) B");
            ulong value;
            return match.Success && ulong.TryParse(match.Groups[1].Value, NumberStyles.None, CultureInfo.InvariantCulture, out value)
                ? value : 0;
        }

        internal Task OpenExtractDialog() { return Extract(); }

        internal Task OpenAbout() { return About(); }

        private async Task Extract()
        {
            if (busy || Archive == null)
                return;
            List<Item> selected = Selected();
            string label = selected.Count == 1 ? selected[0].Name : Format.Count(selected.Count, "item", "itens");
            ExtractRequest request = ExtractDialog.Show(Window, Archive.File, selected.Count, label);
            if (request == null)
                return;
            // A whole .holo into a new folder can free its own space when keeping it does not fit.
            if (!request.Selection && !Archive.External && !Directory.Exists(request.Destination)) {
                SpacePlan plan = await SpacePlan.Read(engine, Archive.File, request.Destination);
                if (plan != null && !plan.KeepFits) {
                    await OfferFreeingSpace(plan, request.Destination);
                    return;
                }
            }
            await ExtractTo(request.Destination, request.Selection ? selected : null, request.OpenWhenDone, null);
        }

        private async Task OfferFreeingSpace(SpacePlan plan, string destination)
        {
            string free = plan.Free.HasValue ? Consume.Size(plan.Free.Value) : "?";
            if (!plan.ConsumeFits) {
                ShowError("Falta espaço no disco", "Os arquivos extraídos ocupam " + Consume.Size(plan.Keep) + " e há " + free
                    + " livres. Mesmo apagando o .holo durante a extração, seriam necessários "
                    + Consume.Size(plan.Consume + plan.Reserve) + ", com a folga de " + Consume.Size(plan.Reserve)
                    + " que o HOLO deixa para o sistema.");
                return;
            }
            if (Unattended)
                return;
            int choice = Prompt.Show(Window, PromptKind.Warning, "Não há espaço para manter o .holo",
                "Os arquivos extraídos ocupam " + Consume.Size(plan.Keep) + " e, com a folga de " + Consume.Size(plan.Reserve)
                + " que o HOLO deixa para o sistema, não cabem nos " + free + " livres. O HOLO pode extrair apagando "
                + "o “" + Archive.Name + "” aos poucos, à medida que os arquivos ficam prontos: assim bastam "
                + Consume.Size(plan.Consume) + ". Depois disso, o .holo deixa de existir.",
                null, "Extrair liberando espaço", "Cancelar");
            if (choice == 0)
                await ExtractFreeingSpace(destination, true);
        }

        /// <summary>
        /// Extracts the whole .holo into a new folder while deleting the archive bit by bit. Without a destination,
        /// it uses a folder named after the archive next to it.
        /// </summary>
        internal async Task<bool> ExtractFreeingSpace(string destination, bool confirmed)
        {
            if (busy || Archive == null || Archive.External)
                return false;
            string archive = Archive.File, name = Archive.Name;
            if (destination == null)
                destination = Files.Unique(Path.GetDirectoryName(archive), Files.FolderStem(archive), false);
            if (!confirmed) {
                SpacePlan plan = await SpacePlan.Read(engine, archive, destination);
                if (plan != null && !plan.ConsumeFits) {
                    await OfferFreeingSpace(plan, destination);
                    return false;
                }
                if (!Unattended && Prompt.Show(Window, PromptKind.Warning, "Extrair e apagar o .holo aos poucos?",
                    "O “" + name + "” será apagado à medida que os arquivos forem extraídos para “" + Path.GetFileName(destination)
                    + "”. " + (plan == null ? "" : "O disco precisa de " + Consume.Size(plan.Consume) + " livres em vez de "
                    + Consume.Size(plan.Keep) + ". ") + "Se precisar do .holo depois, guarde uma cópia em outro lugar antes.",
                    null, "Extrair e apagar", "Cancelar") != 0)
                    return false;
            }
            Unmount(false);
            return await RunFreeingSpace(archive, destination);
        }

        /// <summary>Runs or continues a consuming extraction; a null destination continues the pending one.</summary>
        internal async Task<bool> RunFreeingSpace(string archive, string destination)
        {
            string name = Path.GetFileName(archive);
            string published = null;
            bool done = await Operate("Extraindo " + name + " e liberando espaço…", async () => {
                await CheckProtocol();
                try {
                    IProgress<EngineProgress> progress = BeginProgress("Extraindo “" + name + "” e liberando espaço", false);
                    published = await Consume.Run(engine, archive, destination, progress);
                    await FinishProgress();
                } finally {
                    EndProgress();
                }
            });
            if (!done) {
                if (Consume.Pending(archive))
                    SetStatus("Extração pausada. Os arquivos já extraídos estão guardados; use Extrair liberando espaço de novo para continuar.",
                        Tone.Warning);
                return false;
            }
            if (Archive != null && string.Equals(Archive.File, archive, StringComparison.OrdinalIgnoreCase))
                CloseArchive();
            SetStatus(name + " foi extraído em " + published + " e apagado.", Tone.Success);
            if (!Unattended && published != null)
                Shell.OpenFolder(published);
            return true;
        }

        /// <summary>
        /// Extracts the whole archive (selection == null) or the selected entries into a folder. A missing
        /// destination is created whole; items placed in an existing folder never replace what is there.
        /// </summary>
        internal async Task<bool> ExtractTo(string destination, List<Item> selection, bool openWhenDone, bool? keepBoth)
        {
            if (busy || Archive == null)
                return false;
            string baseFolder = selection == null || showingResults ? "" : folder;
            bool exists = Directory.Exists(destination);
            List<string> names = selection == null
                ? Archive.Children[""].Select(item => item.Name).ToList()
                : selection.Select(item => Relative(item.Path, baseFolder).Split('\\')[0]).Distinct().ToList();
            bool keep = false;
            if (exists) {
                List<string> conflicts = Files.Conflicts(names, destination);
                if (conflicts.Count > 0) {
                    if (keepBoth == null)
                        keepBoth = !Unattended && Prompt.Show(Window, PromptKind.Warning, "Já existem itens com esses nomes",
                            Format.Count(conflicts.Count, "item já existe", "itens já existem") + " em " + destination + ": "
                            + Files.Describe(conflicts) + ".\nO HOLO não substitui arquivos. Os itens extraídos podem receber um nome numerado.",
                            null, "Manter os dois", "Cancelar") == 0;
                    if (keepBoth != true) {
                        SetStatus("Extração cancelada: nada foi alterado no destino.", Tone.Warning);
                        return false;
                    }
                    keep = true;
                }
            }
            int total = 0;
            bool done = await Operate(selection == null ? "Extraindo " + Archive.Name + "…" : "Extraindo a seleção…", async () => {
                await CheckProtocol();
                string parent = exists ? destination : Path.GetDirectoryName(destination);
                if (string.IsNullOrEmpty(parent))
                    throw new IOException("Escolha uma pasta de destino dentro de uma unidade existente.");
                Directory.CreateDirectory(parent);
                string staging = Files.CreateStaging(parent);
                try {
                    string output = Path.Combine(staging, "output");
                    if (selection == null) {
                        IProgress<EngineProgress> progress = BeginProgress("Extraindo “" + Archive.Name + "”", Archive.External);
                        await engine.Read(progress, Archive.External ? new[] { "compat", "extract", Archive.File, output }
                            : Paths.Reader("unpack-dir", Archive.File, output));
                        total = Archive.FileCount;
                    } else {
                        Directory.CreateDirectory(output);
                        var files = new List<Item>();
                        var seen = new HashSet<string>(StringComparer.Ordinal);
                        foreach (Item item in selection) {
                            if (!item.IsDirectory) {
                                if (seen.Add(item.Path))
                                    files.Add(item);
                                continue;
                            }
                            Directory.CreateDirectory(Path.Combine(output, Relative(item.Path, baseFolder)));
                            foreach (Item nested in Archive.Below(item.Path)) {
                                if (nested.IsDirectory)
                                    Directory.CreateDirectory(Path.Combine(output, Relative(nested.Path, baseFolder)));
                                else if (seen.Add(nested.Path))
                                    files.Add(nested);
                            }
                        }
                        IProgress<EngineProgress> progress = BeginProgress(files.Count == 1 ? "Extraindo “" + files[0].Name + "”"
                            : "Extraindo " + Format.Count(files.Count, "item selecionado", "itens selecionados"), false);
                        var selected = new SelectionProgress(progress, files.Aggregate(0UL, (sum, item) => sum + item.Size),
                            (ulong)files.Count, !Archive.External);
                        foreach (Item file in files) {
                            total++;
                            SetStatus("Extraindo " + total.ToString("N0", Format.Culture) + " de "
                                + files.Count.ToString("N0", Format.Culture) + ": " + file.Name, Tone.Busy);
                            string target = Path.Combine(output, Relative(file.Path, baseFolder));
                            Directory.CreateDirectory(Path.GetDirectoryName(target));
                            await engine.Read(selected, ExtractArguments(file.Path, target));
                            selected.Finished(file.Size);
                        }
                    }
                    if (exists)
                        Files.Place(output, destination, keep);
                    else
                        Directory.Move(output, destination);
                    await FinishProgress();
                } finally {
                    EndProgress();
                    Files.DeleteStaging(staging);
                }
            });
            if (!done)
                return false;
            SetStatus("Extração concluída: " + Format.Count(total, "arquivo conferido", "arquivos conferidos") + " em "
                + destination + ".", Tone.Success);
            if (openWhenDone && !Unattended)
                Shell.OpenFolder(destination);
            return true;
        }

        private static string Relative(string path, string baseFolder)
        {
            string relative = baseFolder.Length > 0 && path.StartsWith(baseFolder + "/", StringComparison.Ordinal)
                ? path.Substring(baseFolder.Length + 1) : path;
            return relative.Replace('/', '\\');
        }

        private string[] ExtractArguments(string entry, string output)
        {
            return Archive.External ? new[] { "compat", "extract-entry", Archive.File, entry, output }
                : Paths.Reader("extract", Archive.File, entry, output);
        }

        internal Task<bool> ExtractEntry(Item item, string output)
        {
            return Operate("Extraindo " + item.Name + "…", async () => {
                try {
                    IProgress<EngineProgress> progress = BeginProgress("Extraindo “" + item.Name + "”", Archive.External);
                    await Files.WriteNew(engine, output, staging => ExtractArguments(item.Path, staging), false, progress);
                    await FinishProgress();
                } finally { EndProgress(); }
                SetStatus("Entrada extraída e conferida.", Tone.Success);
            });
        }

        private async Task View()
        {
            Item item = SingleSelection();
            if (item == null || Archive == null)
                return;
            if (item.IsDirectory) {
                await Activate(item);
                return;
            }
            if (Archive.External) {
                await Extract();
                return;
            }
            if (detailsPane.Visibility != Visibility.Visible) {
                ShowDetails(true);
                settings.Save();
            }
            previewed = null;
            await LoadPreview(item);
        }

        internal async Task<bool> Verify()
        {
            if (busy || Archive == null)
                return false;
            string text = null;
            bool done = await Operate("Verificando a integridade de " + Archive.Name + "…", async () => {
                if (Archive.External) {
                    text = await engine.Read("compat", "test", Archive.File);
                    return;
                }
                EngineReply reply = await engine.Run(Paths.Reader("verify", Archive.File));
                text = (reply.Output + reply.Error).Trim();
                if (reply.ExitCode != 0 && !text.Contains("archive\t"))
                    throw new IOException(Clean(reply.Error));
            });
            if (!done)
                return false;
            health = Archive.External ? null : Health.Parse(text);
            report = text;
            reportTitle = "RELATÓRIO DE VERIFICAÇÃO";
            rows.UnselectAll();
            UpdateDetails();
            if (health == null || health.State == "Intact")
                SetStatus("Verificação concluída: o arquivo está íntegro.", Tone.Success);
            else if (health.State == "Recovered")
                SetStatus("A proteção corrigiu danos. Grave uma cópia com Reparar.", Tone.Warning);
            else
                SetStatus("Faltam dados. Use Resgatar para exportar os arquivos completos.", Tone.Error);
            return true;
        }

        internal string ReportText { get { return report; } }

        private async Task Heal()
        {
            if (busy || Archive == null || Archive.External || Archive.SnapshotCount > 0)
                return;
            string output = SaveCopyAs(Files.FolderStem(Archive.File) + ".reparado.holo", "Salvar a cópia reparada");
            if (output == null || !await MakeCopy("heal", output) || Unattended)
                return;
            if (Prompt.Show(Window, PromptKind.Success, "Cópia reparada gravada", output, null, "Abrir a cópia", "Fechar") == 0)
                await OpenArchive(output);
        }

        private async Task Index()
        {
            if (busy || Archive == null)
                return;
            string output = SaveCopyAs(Files.FolderStem(Archive.File) + ".indexado.holo", "Salvar a cópia indexada");
            if (output == null || !await MakeCopy("index", output) || Unattended)
                return;
            if (Prompt.Show(Window, PromptKind.Success, "Cópia indexada gravada",
                "A cópia aceita busca por conceitos, em português e inglês, sem conexão.\n" + output, null,
                "Abrir a cópia", "Fechar") == 0)
                await OpenArchive(output);
        }

        private string SaveCopyAs(string name, string title)
        {
            string folderPath = Path.GetDirectoryName(Archive.File);
            var dialog = new SaveFileDialog {
                Filter = "Arquivos HOLO (*.holo)|*.holo", OverwritePrompt = false, AddExtension = true, DefaultExt = ".holo",
                InitialDirectory = folderPath, FileName = Path.GetFileName(Files.Unique(folderPath, name, true)), Title = title
            };
            if (dialog.ShowDialog(Window) != true)
                return null;
            if (Files.Exists(dialog.FileName)) {
                ShowError("O destino já existe", "Escolha um nome novo. O HOLO não substitui arquivos existentes.");
                return null;
            }
            return dialog.FileName;
        }

        internal async Task<bool> MakeCopy(string operation, string output)
        {
            string result = null;
            bool heal = operation == "heal";
            bool done = await Operate(heal ? "Reparando em uma cópia nova…" : "Gerando o índice semântico…", async () => {
                result = await Files.WriteNew(engine, output, staging => Paths.Reader(operation, Archive.File, staging), false);
            });
            if (!done)
                return false;
            report = result.Trim();
            reportTitle = heal ? "REPARO" : "ÍNDICE SEMÂNTICO";
            rows.UnselectAll();
            UpdateDetails();
            SetStatus((heal ? "Cópia reparada e verificada: " : "Cópia indexada gravada: ") + Path.GetFileName(output), Tone.Success);
            return true;
        }

        private async Task Salvage()
        {
            if (busy || Archive == null)
                return;
            string parent = Path.GetDirectoryName(Archive.File);
            string target = Files.Unique(parent, Files.FolderStem(Archive.File) + " (resgate)", false);
            int choice = Prompt.Show(Window, PromptKind.Question, "Resgatar arquivos íntegros",
                "Os arquivos completos, com BLAKE3 conferido, vão para uma pasta nova. Entradas com dados ausentes ficam de fora e aparecem no relatório.",
                target, "Resgatar", "Escolher outra pasta…", "Cancelar");
            if (choice == 1) {
                string chosen = Shell.PickFolder(Window, "Escolha onde criar a pasta do resgate", parent);
                if (chosen == null)
                    return;
                target = Files.Unique(chosen, Path.GetFileName(target), false);
            } else if (choice != 0) {
                return;
            }
            await SalvageTo(target);
        }

        internal async Task<bool> SalvageTo(string target)
        {
            string result = null;
            bool done = await Operate("Resgatando os arquivos íntegros…", async () => {
                result = await Files.WriteNew(engine, target, staging => Paths.Reader("salvage", Archive.File, staging), true);
            });
            if (!done)
                return false;
            report = result.Trim();
            reportTitle = "RESGATE";
            rows.UnselectAll();
            UpdateDetails();
            string summary = ArchiveIndex.Lines(result).FirstOrDefault() ?? "";
            Match counts = Regex.Match(summary, @"Exported (\d+) verified files; (\d+) missing");
            string message = counts.Success
                ? counts.Groups[1].Value + " arquivo(s) exportado(s); " + counts.Groups[2].Value + " ausente(s)."
                : "Resgate concluído.";
            SetStatus(message + " " + target, counts.Success && counts.Groups[2].Value == "0" ? Tone.Success : Tone.Warning);
            if (!Unattended && Prompt.Show(Window, PromptKind.Success, "Resgate concluído", message, target, "Abrir a pasta", "Fechar") == 0)
                Shell.OpenFolder(target);
            return true;
        }

        private async Task Dictionaries()
        {
            if (busy)
                return;
            int imported = Directory.Exists(Paths.Dictionaries) ? Directory.GetFiles(Paths.Dictionaries, "*.hdict").Length : 0;
            int choice = Prompt.Show(Window, PromptKind.Info, "Dicionários locais",
                "Um dicionário .hdict ajuda a compactar dados parecidos. Quem extrai precisa do mesmo pacote. "
                + Format.Count(imported, "dicionário importado", "dicionários importados") + " no cache do usuário.",
                Paths.Dictionaries, "Importar…", "Inspecionar…", "Fechar");
            if (choice != 0 && choice != 1)
                return;
            var picker = new OpenFileDialog { Filter = "Dicionários HOLO (*.hdict)|*.hdict", Title = "Escolha um dicionário" };
            if (choice == 1 && Directory.Exists(Paths.Dictionaries))
                picker.InitialDirectory = Paths.Dictionaries;
            if (picker.ShowDialog(Window) != true)
                return;
            string info = null;
            bool done = await Operate("Verificando o dicionário…", async () => {
                await CheckProtocol();
                info = await engine.Read("dict", "inspect", picker.FileName);
                if (choice == 0) {
                    writes = true;
                    SetActionState();
                    Directory.CreateDirectory(Paths.Dictionaries);
                    await engine.Read("dict", "import", picker.FileName, Paths.Dictionaries);
                }
            });
            if (!done)
                return;
            SetStatus(choice == 0 ? "Dicionário importado." : "Dicionário verificado.", Tone.Success);
            Prompt.Show(Window, PromptKind.Success, choice == 0 ? "Dicionário importado" : "Dicionário verificado",
                Path.GetFileName(picker.FileName), info.Trim(), "OK");
        }

        private async Task About()
        {
            string engineVersion = "indisponível";
            if (!busy)
                await Operate("Consultando o motor…", async () => {
                    engineVersion = (await engine.Read("--version")).Trim();
                }, true);
            int choice = Prompt.Show(Window, PromptKind.Brand, "HOLO Studio " + Program.Version,
                "Arquivador com compactação sem perdas, prévia, busca e recuperação de danos. Criado por PedroVitor-Dev "
                + "e colaboradores, como software livre.",
                "Studio " + Program.Version + "\nMotor: " + engineVersion + "\nProtocolo do Studio: 3"
                + "\nLicença: GNU AGPL-3.0-only"
                + "\nCódigo, versões e relatos de problemas: github.com/PedroVitor-Dev/HOLO-Archiver"
                + "\nUsa projetos de código aberto como RaptorQ, Zstandard, BLAKE3, FastCDC, libarchive e WinFsp;"
                + " a lista completa e as licenças estão em components.md, no repositório."
                + "\nO HOLO só usa a internet para procurar atualizações no GitHub e capas de jogos; o resto funciona sem conexão.",
                "Abrir no GitHub", "Procurar atualizações", "OK");
            if (choice == 0)
                Shell.OpenDocument(Updater.Project);
            else if (choice == 1)
                await CheckForUpdates(true);
        }

        private void OpenManual()
        {
            string manual = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "studio.md");
            if (File.Exists(manual))
                Shell.OpenDocument(manual);
            else
                ShowError("Manual não encontrado", "O manual studio.md acompanha o pacote de instalação do HOLO Studio.");
        }

        private async Task CheckProtocol()
        {
            if (protocolChecked)
                return;
            if ((await engine.Read("studio-protocol")).Trim() != "3")
                throw new IOException("A versão do motor HOLO é incompatível com o Studio. Reinstale o HOLO Studio.");
            protocolChecked = true;
        }
    }
}
