using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Diagnostics;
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
            BuildLanguageMenu();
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
            if (Updater.Packaged) {
                // The Microsoft Store updates a packaged copy; GitHub updates would not apply to it.
                foreach (string name in new[] { "MenuUpdates", "MenuAutoUpdates", "UpdatesSeparator" })
                    Find<FrameworkElement>(name).Visibility = Visibility.Collapsed;
            }
            Find<System.Windows.Documents.Hyperlink>("WelcomeGitHub").RequestNavigate += (sender, args) => {
                Shell.OpenDocument(args.Uri.AbsoluteUri);
                args.Handled = true;
            };
            Command("About", "MenuAbout", "G.Circle", "G.InfoMark", About);
        }

        /// <summary>Lists the languages under Exibir > Idioma; the first item follows Windows.</summary>
        private void BuildLanguageMenu()
        {
            MenuItem parent = Find<MenuItem>("MenuLanguage");
            string saved = L.Saved;
            Language chosen = saved == null ? null : L.Match(new[] { saved });
            var system = new MenuItem { Header = L.T("Igual ao _sistema"), IsChecked = chosen == null };
            system.Click += (sender, args) => ChooseLanguage(null);
            parent.Items.Add(system);
            parent.Items.Add(new Separator());
            foreach (Language language in L.All) {
                Language value = language;
                // The names stay in their own language and script, so anyone can find theirs.
                var item = new MenuItem { Header = value.Name, IsChecked = chosen == value };
                item.SetValue(FrameworkElement.LanguageProperty, System.Windows.Markup.XmlLanguage.GetLanguage(value.Tag));
                item.FlowDirection = value.RightToLeft ? FlowDirection.RightToLeft : FlowDirection.LeftToRight;
                item.Click += (sender, args) => ChooseLanguage(value);
                parent.Items.Add(item);
            }
        }

        private void ChooseLanguage(Language language)
        {
            string saved = L.Saved;
            Language before = saved == null ? null : L.Match(new[] { saved });
            if (before == language)
                return;
            try {
                L.Save(language);
            } catch (Exception error) {
                if (error is IOException || error is UnauthorizedAccessException) {
                    ShowError(L.T("Não foi possível salvar o idioma"), error.Message);
                    return;
                }
                throw;
            }
            MenuItem parent = Find<MenuItem>("MenuLanguage");
            for (int i = 0; i < parent.Items.Count; i++) {
                var item = parent.Items[i] as MenuItem;
                if (item != null)
                    item.IsChecked = i == 0 ? language == null : L.All[i - 2] == language;
            }
            Language next = L.Choose(Environment.GetEnvironmentVariable("HOLO_LANG"), L.Saved, L.SystemLanguages());
            if (next == L.Current) {
                SetStatus(L.T("Idioma salvo."), Tone.Success);
                return;
            }
            if (Unattended)
                return;
            int choice = Prompt.Show(Window, PromptKind.Question, L.T("Reiniciar o HOLO Studio?"),
                L.F("O HOLO Studio vai aparecer em {0} na próxima vez que abrir. O menu do Explorador e o holo na linha de comando também passam a usar esse idioma.",
                next.Name), null, L.T("Reiniciar agora"), L.T("Depois"));
            if (choice != 0)
                return;
            string executable = System.Reflection.Assembly.GetExecutingAssembly().Location;
            Window.Closed += (sender, args) => Process.Start(new ProcessStartInfo(executable) { UseShellExecute = false });
            Window.Close();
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
            entries.Add(Entry(selected.Count == 1 ? L.T("Extrair para…") : L.T("Extrair seleção para…"), "G.Tray", "G.ArrowOut", Extract));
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
            var item = new MenuItem { Header = L.T(header) };
            if (line != null || accent != null)
                item.Icon = Theme.MenuGlyph(line, accent);
            item.Click += async (sender, args) => await action();
            return item;
        }

        private void Copy(string text)
        {
            try {
                Clipboard.SetText(text);
                SetStatus(L.T("Copiado para a área de transferência."), Tone.Success);
            } catch (System.Runtime.InteropServices.COMException) {
                SetStatus(L.T("A área de transferência está ocupada. Tente de novo."), Tone.Warning);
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
                    SetStatus(L.T("O WinFsp não está instalado."), Tone.Warning);
                    return;
                }
                int choice = Prompt.Show(Window, PromptKind.Info, L.T("Instale o WinFsp para montar arquivos"),
                    L.T("O HOLO usa o WinFsp, gratuito e de código aberto, para mostrar um .holo como uma unidade do Windows. "
                    + "A instalação é feita uma vez e pede permissão de administrador."), null,
                    L.T("Baixar o WinFsp"), L.T("Agora não"));
                if (choice == 0)
                    Shell.OpenDocument(MountSession.WinFspPage);
                return;
            }
            string archive = Archive.File, name = Path.GetFileName(archive);
            MountSession session = null;
            if (!await Operate(L.F("Montando {0} como unidade…", name), async () => {
                session = await MountSession.Start(engine.Executable, archive);
            }))
                return;
            mounted = session;
            session.Ended += () => Window.Dispatcher.BeginInvoke(new Action(() => {
                if (mounted != session)
                    return;
                mounted = null;
                UpdateMount();
                SetStatus(L.F("A unidade {0} foi desmontada.", session.Drive), Tone.Warning);
            }));
            UpdateMount();
            SetStatus(L.F("{0} está montado como {1}, somente leitura. Clique em Desmontar ao terminar.", name, session.Drive),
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
                SetStatus(L.F("Unidade {0} desmontada.", session.Drive), Tone.Neutral);
        }

        internal string MountedDrive { get { return mounted == null ? null : mounted.Drive; } }

        private void UpdateMount()
        {
            Button button;
            if (tools.TryGetValue("Mount", out button)) {
                button.Content = mounted == null ? L.T("Montar") : L.T("Desmontar");
                AutomationProperties.SetName(button, (string)button.Content);
                button.ToolTip = mounted == null ? L.T("Abrir o .holo como uma unidade do Windows, somente leitura (Ctrl+M)")
                    : L.F("Desmontar a unidade {0} (Ctrl+M)", mounted.Drive);
            }
            MenuItem item;
            if (menu.TryGetValue("Mount", out item))
                item.Header = mounted == null ? L.T("_Montar como unidade") : L.F("Des_montar {0}", mounted.Drive);
            SetActionState();
        }

        private async Task PickArchive()
        {
            if (busy)
                return;
            var dialog = new OpenFileDialog {
                Filter = L.T("Arquivos compactados") + "|" + ExternalArchive.Filter + "|" + L.T("Todos os arquivos") + "|*.*",
                CheckFileExists = true, Title = L.T("Abrir arquivo compactado")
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
            bool written = await Operate(L.F("Compactando {0}…", Path.GetFileName(request.Source.TrimEnd('\\'))), async () => {
                await CheckProtocol();
                result = await Files.WriteNew(engine, request.Target, request.Arguments, false);
            });
            if (!written || closeRequested || !await OpenArchive(request.Target))
                return false;
            report = result.Trim();
            reportTitle = L.T("RESUMO DA COMPACTAÇÃO");
            UpdateDetails();
            ulong original = PackField(result, "Original"), stored = PackField(result, "Archive");
            SetStatus(L.F("Arquivo criado: {0} → {1} ({2} do original, com proteção).", Format.Bytes(original),
                Format.Bytes(stored), Format.Percent(stored, original)), Tone.Success);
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
                ShowError(L.T("Falta espaço no disco"), L.F("Os arquivos extraídos ocupam {0} e há {1} livres. Mesmo apagando o .holo "
                    + "durante a extração, seriam necessários {2}, com a folga de {3} que o HOLO deixa para o sistema.",
                    Consume.Size(plan.Keep), free, Consume.Size(plan.Consume + plan.Reserve), Consume.Size(plan.Reserve)));
                return;
            }
            if (Unattended)
                return;
            int choice = Prompt.Show(Window, PromptKind.Warning, L.T("Não há espaço para manter o .holo"),
                L.F("Os arquivos extraídos ocupam {0} e, com a folga de {1} que o HOLO deixa para o sistema, não cabem nos "
                + "{2} livres. O HOLO pode extrair apagando o “{3}” aos poucos, à medida que os arquivos ficam prontos: "
                + "assim bastam {4}. Depois disso, o .holo deixa de existir.", Consume.Size(plan.Keep),
                Consume.Size(plan.Reserve), free, Archive.Name, Consume.Size(plan.Consume)),
                null, L.T("Extrair liberando espaço"), L.T("Cancelar"));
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
                if (!Unattended && Prompt.Show(Window, PromptKind.Warning, L.T("Extrair e apagar o .holo aos poucos?"),
                    L.F("O “{0}” será apagado à medida que os arquivos forem extraídos para “{1}”.", name,
                    Path.GetFileName(destination)) + " " + (plan == null ? "" : L.F("O disco precisa de {0} livres em vez de {1}.",
                    Consume.Size(plan.Consume), Consume.Size(plan.Keep)) + " ")
                    + L.T("Se precisar do .holo depois, guarde uma cópia em outro lugar antes."),
                    null, L.T("Extrair e apagar"), L.T("Cancelar")) != 0)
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
            bool done = await Operate(L.F("Extraindo {0} e liberando espaço…", name), async () => {
                await CheckProtocol();
                try {
                    IProgress<EngineProgress> progress = BeginProgress(L.F("Extraindo “{0}” e liberando espaço", name), false);
                    published = await Consume.Run(engine, archive, destination, progress);
                    await FinishProgress();
                } finally {
                    EndProgress();
                }
            });
            if (!done) {
                if (Consume.Pending(archive))
                    SetStatus(L.T("Extração pausada. Os arquivos já extraídos estão guardados; use Extrair liberando espaço de novo para continuar."),
                        Tone.Warning);
                return false;
            }
            if (Archive != null && string.Equals(Archive.File, archive, StringComparison.OrdinalIgnoreCase))
                CloseArchive();
            SetStatus(L.F("{0} foi extraído em {1} e apagado.", name, published), Tone.Success);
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
                        keepBoth = !Unattended && Prompt.Show(Window, PromptKind.Warning, L.T("Já existem itens com esses nomes"),
                            L.F("{0} em {1}: {2}.", Format.Count(conflicts.Count, "item já existe", "itens já existem"),
                            destination, Files.Describe(conflicts))
                            + "\n" + L.T("O HOLO não substitui arquivos. Os itens extraídos podem receber um nome numerado."),
                            null, L.T("Manter os dois"), L.T("Cancelar")) == 0;
                    if (keepBoth != true) {
                        SetStatus(L.T("Extração cancelada: nada foi alterado no destino."), Tone.Warning);
                        return false;
                    }
                    keep = true;
                }
            }
            int total = 0;
            bool done = await Operate(selection == null ? L.F("Extraindo {0}…", Archive.Name) : L.T("Extraindo a seleção…"), async () => {
                await CheckProtocol();
                string parent = exists ? destination : Path.GetDirectoryName(destination);
                if (string.IsNullOrEmpty(parent))
                    throw new IOException(L.T("Escolha uma pasta de destino dentro de uma unidade existente."));
                Directory.CreateDirectory(parent);
                string staging = Files.CreateStaging(parent);
                try {
                    string output = Path.Combine(staging, "output");
                    if (selection == null) {
                        IProgress<EngineProgress> progress = BeginProgress(L.F("Extraindo “{0}”", Archive.Name), Archive.External);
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
                        IProgress<EngineProgress> progress = BeginProgress(files.Count == 1 ? L.F("Extraindo “{0}”", files[0].Name)
                            : L.F("Extraindo {0}", Format.Count(files.Count, "item selecionado", "itens selecionados")), false);
                        var selected = new SelectionProgress(progress, files.Aggregate(0UL, (sum, item) => sum + item.Size),
                            (ulong)files.Count, !Archive.External);
                        foreach (Item file in files) {
                            total++;
                            SetStatus(L.F("Extraindo {0} de {1}: {2}", total.ToString("N0", Format.Culture),
                                files.Count.ToString("N0", Format.Culture), file.Name), Tone.Busy);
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
            SetStatus(L.F("Extração concluída: {0} em {1}.", Format.Count(total, "arquivo conferido", "arquivos conferidos"),
                destination), Tone.Success);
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
            return Operate(L.F("Extraindo {0}…", item.Name), async () => {
                try {
                    IProgress<EngineProgress> progress = BeginProgress(L.F("Extraindo “{0}”", item.Name), Archive.External);
                    await Files.WriteNew(engine, output, staging => ExtractArguments(item.Path, staging), false, progress);
                    await FinishProgress();
                } finally { EndProgress(); }
                SetStatus(L.T("Entrada extraída e conferida."), Tone.Success);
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
            bool done = await Operate(L.F("Verificando a integridade de {0}…", Archive.Name), async () => {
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
            reportTitle = L.T("RELATÓRIO DE VERIFICAÇÃO");
            rows.UnselectAll();
            UpdateDetails();
            if (health == null || health.State == "Intact")
                SetStatus(L.T("Verificação concluída: o arquivo está íntegro."), Tone.Success);
            else if (health.State == "Recovered")
                SetStatus(L.T("A proteção corrigiu danos. Grave uma cópia com Reparar."), Tone.Warning);
            else
                SetStatus(L.T("Faltam dados. Use Resgatar para exportar os arquivos completos."), Tone.Error);
            return true;
        }

        internal string ReportText { get { return report; } }

        private async Task Heal()
        {
            if (busy || Archive == null || Archive.External || Archive.SnapshotCount > 0)
                return;
            string output = SaveCopyAs(Files.FolderStem(Archive.File) + L.T(".reparado.holo"), L.T("Salvar a cópia reparada"));
            if (output == null || !await MakeCopy("heal", output) || Unattended)
                return;
            if (Prompt.Show(Window, PromptKind.Success, L.T("Cópia reparada gravada"), output, null, L.T("Abrir a cópia"), L.T("Fechar")) == 0)
                await OpenArchive(output);
        }

        private async Task Index()
        {
            if (busy || Archive == null)
                return;
            string output = SaveCopyAs(Files.FolderStem(Archive.File) + L.T(".indexado.holo"), L.T("Salvar a cópia indexada"));
            if (output == null || !await MakeCopy("index", output) || Unattended)
                return;
            if (Prompt.Show(Window, PromptKind.Success, L.T("Cópia indexada gravada"),
                L.T("A cópia aceita busca por conceitos, em português e inglês, sem conexão.") + "\n" + output, null,
                L.T("Abrir a cópia"), L.T("Fechar")) == 0)
                await OpenArchive(output);
        }

        private string SaveCopyAs(string name, string title)
        {
            string folderPath = Path.GetDirectoryName(Archive.File);
            var dialog = new SaveFileDialog {
                Filter = L.T("Arquivos HOLO (*.holo)") + "|*.holo", OverwritePrompt = false, AddExtension = true, DefaultExt = ".holo",
                InitialDirectory = folderPath, FileName = Path.GetFileName(Files.Unique(folderPath, name, true)), Title = title
            };
            if (dialog.ShowDialog(Window) != true)
                return null;
            if (Files.Exists(dialog.FileName)) {
                ShowError(L.T("O destino já existe"), L.T("Escolha um nome novo. O HOLO não substitui arquivos existentes."));
                return null;
            }
            return dialog.FileName;
        }

        internal async Task<bool> MakeCopy(string operation, string output)
        {
            string result = null;
            bool heal = operation == "heal";
            bool done = await Operate(heal ? L.T("Reparando em uma cópia nova…") : L.T("Gerando o índice semântico…"), async () => {
                result = await Files.WriteNew(engine, output, staging => Paths.Reader(operation, Archive.File, staging), false);
            });
            if (!done)
                return false;
            report = result.Trim();
            reportTitle = heal ? L.T("REPARO") : L.T("ÍNDICE SEMÂNTICO");
            rows.UnselectAll();
            UpdateDetails();
            SetStatus(L.F(heal ? "Cópia reparada e verificada: {0}" : "Cópia indexada gravada: {0}", Path.GetFileName(output)), Tone.Success);
            return true;
        }

        private async Task Salvage()
        {
            if (busy || Archive == null)
                return;
            string parent = Path.GetDirectoryName(Archive.File);
            string target = Files.Unique(parent, Files.FolderStem(Archive.File) + L.T(" (resgate)"), false);
            int choice = Prompt.Show(Window, PromptKind.Question, L.T("Resgatar arquivos íntegros"),
                L.T("Os arquivos completos, com BLAKE3 conferido, vão para uma pasta nova. Entradas com dados ausentes ficam de fora e aparecem no relatório."),
                target, L.T("Resgatar"), L.T("Escolher outra pasta…"), L.T("Cancelar"));
            if (choice == 1) {
                string chosen = Shell.PickFolder(Window, L.T("Escolha onde criar a pasta do resgate"), parent);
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
            bool done = await Operate(L.T("Resgatando os arquivos íntegros…"), async () => {
                result = await Files.WriteNew(engine, target, staging => Paths.Reader("salvage", Archive.File, staging), true);
            });
            if (!done)
                return false;
            report = result.Trim();
            reportTitle = L.T("RESGATE");
            rows.UnselectAll();
            UpdateDetails();
            string summary = ArchiveIndex.Lines(result).FirstOrDefault() ?? "";
            Match counts = Regex.Match(summary, @"Exported (\d+) verified files; (\d+) missing");
            string message = counts.Success
                ? L.F("{0} arquivo(s) exportado(s); {1} ausente(s).", counts.Groups[1].Value, counts.Groups[2].Value)
                : L.T("Resgate concluído.");
            SetStatus(message + " " + target, counts.Success && counts.Groups[2].Value == "0" ? Tone.Success : Tone.Warning);
            if (!Unattended && Prompt.Show(Window, PromptKind.Success, L.T("Resgate concluído"), message, target, L.T("Abrir a pasta"), L.T("Fechar")) == 0)
                Shell.OpenFolder(target);
            return true;
        }

        private async Task Dictionaries()
        {
            if (busy)
                return;
            int imported = Directory.Exists(Paths.Dictionaries) ? Directory.GetFiles(Paths.Dictionaries, "*.hdict").Length : 0;
            int choice = Prompt.Show(Window, PromptKind.Info, L.T("Dicionários locais"),
                L.T("Um dicionário .hdict ajuda a compactar dados parecidos. Quem extrai precisa do mesmo pacote.") + " "
                + L.F("{0} no cache do usuário.", Format.Count(imported, "dicionário importado", "dicionários importados")),
                Paths.Dictionaries, L.T("Importar…"), L.T("Inspecionar…"), L.T("Fechar"));
            if (choice != 0 && choice != 1)
                return;
            var picker = new OpenFileDialog { Filter = L.T("Dicionários HOLO (*.hdict)") + "|*.hdict", Title = L.T("Escolha um dicionário") };
            if (choice == 1 && Directory.Exists(Paths.Dictionaries))
                picker.InitialDirectory = Paths.Dictionaries;
            if (picker.ShowDialog(Window) != true)
                return;
            string info = null;
            bool done = await Operate(L.T("Verificando o dicionário…"), async () => {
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
            SetStatus(choice == 0 ? L.T("Dicionário importado.") : L.T("Dicionário verificado."), Tone.Success);
            Prompt.Show(Window, PromptKind.Success, choice == 0 ? L.T("Dicionário importado") : L.T("Dicionário verificado"),
                Path.GetFileName(picker.FileName), info.Trim(), "OK");
        }

        private async Task About()
        {
            string engineVersion = L.T("indisponível");
            if (!busy)
                await Operate(L.T("Consultando o motor…"), async () => {
                    engineVersion = (await engine.Read("--version")).Trim();
                }, true);
            int choice = Prompt.Show(Window, PromptKind.Brand, "HOLO Studio " + Program.Version,
                L.T("Arquivador com compactação sem perdas, prévia, busca e recuperação de danos. Criado por PedroVitor-Dev "
                + "e colaboradores, como software livre."),
                "Studio " + Program.Version + "\n" + L.F("Motor: {0}", engineVersion) + "\n" + L.T("Protocolo do Studio: 3")
                + "\n" + L.T("Licença: GNU AGPL-3.0-only")
                + "\n" + L.T("Código, versões e relatos de problemas: github.com/PedroVitor-Dev/HOLO-Archiver")
                + "\n" + L.T("Usa projetos de código aberto como RaptorQ, Zstandard, BLAKE3, FastCDC, libarchive e WinFsp;"
                + " a lista completa e as licenças estão em components.md, no repositório.")
                + "\n" + L.T("O HOLO só usa a internet para procurar atualizações no GitHub e capas de jogos; o resto funciona sem conexão.")
                + "\n" + L.F("Idioma: {0}", L.Current.Name) + (L.PendingReview ? " " + L.T("(tradução automática, aguardando revisão nativa)") : ""),
                L.T("Abrir no GitHub"), L.T("Procurar atualizações"), "OK");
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
                ShowError(L.T("Manual não encontrado"), L.T("O manual studio.md acompanha o pacote de instalação do HOLO Studio."));
        }

        private async Task CheckProtocol()
        {
            if (protocolChecked)
                return;
            if ((await engine.Read("studio-protocol")).Trim() != "3")
                throw new IOException(L.T("A versão do motor HOLO é incompatível com o Studio. Reinstale o HOLO Studio."));
            protocolChecked = true;
        }
    }
}
