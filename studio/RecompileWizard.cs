using Microsoft.Win32;
using System;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Media;

namespace HoloStudio
{
    internal sealed partial class Studio
    {
        private Task RecompileSelection()
        {
            Item single = SingleSelection();
            return OpenRecompile(Archive != null && !Archive.External ? single : null);
        }

        private Task OpenRecompile(Item item)
        {
            if (busy) return Done;
            RecompileSource source = item != null && !item.IsDirectory
                ? new RecompileSource(Archive.File, item.Path) : null;
            RecompileWizard.Show(Window, engine.Executable, source);
            return Done;
        }
    }

    internal sealed class RecompileProfile
    {
        internal static readonly RecompileProfile[] All = {
            new RecompileProfile("Game Boy Advance", "ARM7TDMI · ARM/Thumb", "Executável offline",
                "Recompile a ROM para Windows x64 e personalize o menu de abertura.", null, "gba"),
            new RecompileProfile("Nintendo 64", "MIPS · R4300i", "Executável offline",
                "Gere um executável com recompilação dinâmica ou exporte C estático com o N64Recomp.", null, "n64"),
            new RecompileProfile("GameCube e Wii", "PowerPC · 32 bits", "Planejado",
                "O adaptador de PowerPC de 32 bits aproveitará o HOLO IR e a infraestrutura de memória.", null, "gamecube"),
            new RecompileProfile("Xbox 360", "PowerPC · Xenon", "Identifica XEX",
                "O HOLO reconhece a assinatura XEX. A tradução de código Xenon está no roteiro.", null, "xbox360"),
            new RecompileProfile("Nintendo Switch", "AArch64", "Recompilação de CPU",
                "Use ELF AArch64, NRO ou NSO com seção de código sem compressão.", "AArch64", "switch"),
            new RecompileProfile("PlayStation 3", "PowerPC64 · PPU", "CPU experimental",
                "Teste rotinas de CPU em ELF PowerPC64. Para uma pasta de jogo, o EBOOT.BIN precisa estar em ELF.", "PowerPC64", "ps3"),
        };

        public string Name { get; private set; }
        public string Cpu { get; private set; }
        public string Status { get; private set; }
        public ImageSource Cover { get; private set; }
        public string AccessibleName { get { return Name + " · " + Status; } }
        internal readonly string Description, RequiredArchitecture;
        public bool CanRecompileCpu { get { return RequiredArchitecture != null; } }

        private RecompileProfile(string name, string cpu, string status, string description, string architecture, string cover)
        {
            Name = L.T(name);
            Cpu = cpu;
            Status = L.T(status);
            Description = L.T(description);
            RequiredArchitecture = architecture;
            using (var stream = typeof(RecompileProfile).Assembly.GetManifestResourceStream("RecompileCover/" + cover + ".png"))
                Cover = GbaMenuLook.LoadArtwork(stream);
        }

        internal static RecompileProfile Detect(ReverseReport report)
        {
            if (report == null || report.Confidence == "hint")
                return null;
            if (report.FormatName == "Game Boy Advance ROM")
                return All[0];
            if (report.FormatName == "Nintendo 64 ROM")
                return All[1];
            if (report.FormatName.StartsWith("Switch ", StringComparison.Ordinal) || report.FormatName == "PFS0 / Switch NSP")
                return All[4];
            if ((report.Evidence ?? new string[0]).Any(line => line.StartsWith("PS3 disc layout", StringComparison.Ordinal)))
                return All[5];
            if (report.FormatName == "Xbox 360 XEX")
                return All[3];
            return null;
        }
    }

    internal sealed class RecompileOutput
    {
        internal static readonly RecompileOutput[] All = {
            new RecompileOutput("Código C", ".c", "Código portátil para editar e compilar em um projeto.", "source", "Salvar código C"),
            new RecompileOutput("LLVM IR", ".ll", "Representação para usar com a toolchain LLVM.", "llvm", "Salvar LLVM IR"),
            new RecompileOutput("Executável Windows", ".exe", "Programa nativo para Windows x64. Requer compilador local.", "build", "Gerar executável"),
        };

        public string Name { get; private set; }
        public string Extension { get; private set; }
        public string Description { get; private set; }
        public string AccessibleName { get { return Name + " · " + Description; } }
        internal readonly string Verb, Filter, Action;
        internal bool NeedsCompiler { get { return Verb != "source"; } }

        private RecompileOutput(string name, string extension, string description, string verb, string action)
        {
            Name = L.T(name);
            Extension = extension;
            Description = L.T(description);
            Verb = verb;
            Filter = Name + "|*" + extension;
            Action = L.T(action);
        }
    }

    internal sealed partial class RecompileWizard
    {
        private enum Page { Origin, Analysis, Export }

        private readonly Window window;
        private readonly Engine engine;
        private readonly ListBox platforms, outputs;
        private readonly ListView archiveEntries;
        private readonly TextBox startAddress, indirectAddresses;
        private readonly CheckBox mapElf;
        private readonly Button next;
        private readonly TextBlock status;
        private readonly FrameworkElement[] pages;
        private readonly Border[] steps;
        private readonly TextBlock[] stepLabels;
        private readonly string automaticClang, automaticCompiler;
        private RecompileSource source;
        private ReverseReport report;
        private RecompilePlan plan;
        private RecompileOptions validatedOptions;
        private string pendingArchive, compilerPath, savedPath;
        private Page page;
        private bool busy;

        internal static void Show(Window owner, string executable, RecompileSource source)
        {
            using (var engine = new Engine(executable))
                new RecompileWizard(owner, engine, source).window.ShowDialog();
        }

        private RecompileWizard(Window owner, Engine engine, RecompileSource source)
        {
            this.engine = engine;
            this.source = source;
            window = Theme.LoadWindow("RecompileWizard.xaml");
            window.Owner = owner;
            platforms = Find<ListBox>("Platforms");
            outputs = Find<ListBox>("OutputFormats");
            archiveEntries = Find<ListView>("ArchiveEntries");
            startAddress = Find<TextBox>("StartAddress");
            indirectAddresses = Find<TextBox>("IndirectAddresses");
            mapElf = Find<CheckBox>("MapElf");
            next = Find<Button>("GoNext");
            status = Find<TextBlock>("WizardStatus");
            pages = new FrameworkElement[] { Find<StackPanel>("OriginPage"), Find<StackPanel>("AnalysisPage"), Find<StackPanel>("ExportPage") };
            steps = new[] { Find<Border>("StepOrigin"), Find<Border>("StepAnalysis"), Find<Border>("StepExport") };
            stepLabels = new[] { Find<TextBlock>("StepOriginText"), Find<TextBlock>("StepAnalysisText"), Find<TextBlock>("StepExportText") };
            automaticClang = RecompileCompiler.OnPath(true);
            automaticCompiler = automaticClang ?? RecompileCompiler.OnPath(false);

            platforms.ItemsSource = RecompileProfile.All;
            outputs.ItemsSource = RecompileOutput.All;
            outputs.SelectedIndex = 0;
            Wire();
            WireCovers();
            WireGba();
            UpdateOrigin();
            Enter(Page.Origin);
        }

        private RecompileProfile SelectedProfile { get { return platforms.SelectedItem as RecompileProfile; } }
        private RecompileOutput SelectedOutput { get { return outputs.SelectedItem as RecompileOutput; } }

        private void Wire()
        {
            platforms.SelectionChanged += (s, e) => UpdateOrigin();
            outputs.SelectionChanged += (s, e) => UpdateExport();
            archiveEntries.SelectionChanged += (s, e) => {
                var entry = archiveEntries.SelectedItem as Item;
                source = entry == null ? null : new RecompileSource(pendingArchive, entry.Path);
                UpdateOrigin();
            };
            Find<TextBox>("ArchiveFilter").TextChanged += (s, e) => ApplyArchiveFilter();
            Find<Button>("AutoPlatform").Click += (s, e) => platforms.SelectedIndex = -1;
            Find<Button>("PickSource").Click += async (s, e) => await PickSource();
            Find<Button>("PickPs3Folder").Click += (s, e) => {
                string directory = Shell.PickFolder(window, L.T("Escolha a pasta com o jogo de PS3"), null);
                if (!string.IsNullOrEmpty(directory)) SetSource(directory);
            };
            Find<Button>("GoBack").Click += (s, e) => Enter(page == Page.Export ? Page.Analysis : Page.Origin);
            Find<Button>("CloseWizard").Click += (s, e) => window.Close();
            Find<Button>("CancelWork").Click += (s, e) => engine.Cancel();
            next.Click += async (s, e) => await Advance();
            startAddress.TextChanged += (s, e) => InvalidatePlan();
            indirectAddresses.TextChanged += (s, e) => InvalidatePlan();
            mapElf.Checked += (s, e) => InvalidatePlan();
            mapElf.Unchecked += (s, e) => InvalidatePlan();
            Find<Button>("OpenInspector").Click += (s, e) => ReverseWorkspace.Show(window, engine.Executable, source.Path, source.Entry);
            Find<Button>("ViewIr").Click += async (s, e) => await Work(L.T("Preparando o HOLO IR…"), async () => {
                ShowTechnical(await source.Run(engine, "ir", validatedOptions, null, null), true);
                Status(L.T("HOLO IR pronto para consulta."), false);
            });
            Find<Button>("UsePathCompiler").Click += (s, e) => {
                compilerPath = null;
                UpdateExport();
            };
            Find<Button>("PickCompiler").Click += (s, e) => {
                string path = RecompileCompiler.Browse(window);
                if (path == null) return;
                compilerPath = path;
                UpdateExport();
            };
            Find<Button>("RevealOutput").Click += (s, e) => {
                if (savedPath != null && File.Exists(savedPath)) Shell.Reveal(savedPath);
            };
            window.AllowDrop = true;
            window.DragOver += (s, e) => {
                e.Effects = DroppedFile(e) == null ? DragDropEffects.None : DragDropEffects.Copy;
                e.Handled = true;
            };
            window.Drop += async (s, e) => {
                e.Handled = true;
                string file = DroppedFile(e);
                if (file != null) await ChooseFile(file);
            };
            window.Closing += (s, e) => {
                if (!busy) return;
                e.Cancel = true;
                engine.Cancel();
            };
        }

        private string DroppedFile(DragEventArgs e)
        {
            if (busy || page != Page.Origin) return null;
            var files = e.Data.GetData(DataFormats.FileDrop) as string[];
            return files != null && files.Length == 1 && (File.Exists(files[0]) || Directory.Exists(files[0])) ? files[0] : null;
        }

        private async Task PickSource()
        {
            var picker = new OpenFileDialog {
                Title = L.T("Escolha um jogo, binário ou pacote HOLO"),
                Filter = L.T("Jogos e binários") + "|*.holo;*.elf;*.nro;*.nso;*.nsp;*.xci;*.nca;*.self;*.sprx;*.pkg;*.gba;*.z64;*.n64;*.v64;*.rom;*.dol;*.gcm;*.wbfs;*.xex;*.iso;*.bin|" + L.T("Todos os arquivos") + "|*.*"
            };
            if (picker.ShowDialog(window) == true) await ChooseFile(picker.FileName);
        }

        private async Task ChooseFile(string file)
        {
            if (Path.GetExtension(file).Equals(".holo", StringComparison.OrdinalIgnoreCase) && File.Exists(file)) {
                await Work(L.T("Lendo o conteúdo do pacote…"), async () => {
                    string lines = await engine.Read(Paths.Reader("list", file, "--long"));
                    var index = ArchiveIndex.Parse(file, lines);
                    var items = index.Entries.Values.Where(item => !item.IsDirectory)
                        .OrderByDescending(item => RecompileSource.LooksExecutable(item.Name))
                        .ThenBy(item => item.Path, StringComparer.OrdinalIgnoreCase).ToArray();
                    pendingArchive = file;
                    source = null;
                    archiveEntries.ItemsSource = items;
                    Find<TextBox>("ArchiveFilter").Clear();
                    ApplyArchiveFilter();
                    Find<Border>("ArchivePicker").Visibility = Visibility.Visible;
                    UpdateOrigin();
                    Find<Border>("ArchivePicker").BringIntoView();
                    if (items.Length == 0) Status(L.T("O pacote não contém entradas de arquivo."), false);
                });
            } else {
                SetSource(file);
            }
        }

        private void ApplyArchiveFilter()
        {
            if (archiveEntries.ItemsSource == null) return;
            string query = Find<TextBox>("ArchiveFilter").Text.Trim();
            var view = CollectionViewSource.GetDefaultView(archiveEntries.ItemsSource);
            view.Filter = query.Length == 0 ? null : new Predicate<object>(item =>
                ((Item)item).Path.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0);
            Find<TextBlock>("ArchiveEntryCount").Text = Format.Count(archiveEntries.Items.Count, "entrada", "entradas");
        }

        private void SetSource(string file)
        {
            archiveEntries.ItemsSource = null;
            pendingArchive = null;
            Find<Border>("ArchivePicker").Visibility = Visibility.Collapsed;
            source = new RecompileSource(file, null);
            UpdateOrigin();
        }

        private void UpdateOrigin()
        {
            if (page != Page.Origin) return;
            RecompileProfile profile = SelectedProfile;
            Find<Button>("AutoPlatform").IsEnabled = profile != null;
            Find<Button>("PickPs3Folder").Visibility = profile == RecompileProfile.All[5] ? Visibility.Visible : Visibility.Collapsed;
            Find<TextBlock>("PlatformNote").Text = profile != null ? profile.Description
                : L.T("Detecção automática ativa. O HOLO confere o cabeçalho do arquivo na próxima etapa.");
            Find<TextBlock>("SourceName").Text = source != null ? source.Name
                : pendingArchive != null ? Path.GetFileName(pendingArchive) : L.T("Escolha a origem");
            TextBlock path = Find<TextBlock>("SourcePath");
            path.Text = source != null ? source.FullName : pendingArchive ?? L.T("Abra ou solte um binário, uma pasta PS3 ou um pacote .holo.");
            path.ToolTip = path.Text;
            UpdateCover();
            Find<Button>("PickSource").Style = (Style)window.FindResource(
                source == null && pendingArchive == null ? (object)"Primary" : typeof(Button));
            Status(source == null && pendingArchive != null ? L.T("Escolha uma entrada para analisar.") : "", false);
            UpdateNext();
        }

        private async Task Advance()
        {
            if (busy || !next.IsEnabled) return;
            if (page == Page.Origin) await Work(L.T("Identificando o formato e a arquitetura…"), Inspect);
            else if (page == Page.Analysis && cartridge != null) Enter(Page.Export);
            else if (page == Page.Analysis && plan == null) await Analyze();
            else if (page == Page.Analysis) Enter(Page.Export);
            else await SaveOutput();
        }

        private async Task Inspect()
        {
            if (source.IsGba || source.IsN64 || SelectedProfile == RecompileProfile.All[0] || SelectedProfile == RecompileProfile.All[1]) {
                await InspectCartridge(source.IsN64 || !source.IsGba && SelectedProfile == RecompileProfile.All[1]);
                Enter(Page.Analysis);
                return;
            }
            cartridge = null;
            report = await source.Inspect(engine);
            var detectedCartridge = RecompileProfile.Detect(report);
            if (detectedCartridge == RecompileProfile.All[0] || detectedCartridge == RecompileProfile.All[1]) {
                await InspectCartridge(detectedCartridge == RecompileProfile.All[1]);
                Enter(Page.Analysis);
                return;
            }
            startAddress.Text = report.EntryAddress.HasValue ? AddressText(report.EntryAddress.Value) : "";
            indirectAddresses.Clear();
            mapElf.IsChecked = false;
            mapElf.Visibility = report.CanMapElf ? Visibility.Visible : Visibility.Collapsed;
            InvalidatePlan();
            Find<TextBlock>("AnalysisTitle").Text = source.Name;
            var detected = RecompileProfile.Detect(report);
            string platform = detected != null ? detected.Name : SelectedProfile != null ? L.F("Selecionado: {0}", SelectedProfile.Name) : null;
            Find<TextBlock>("AnalysisSource").Text = string.Join(" · ",
                new[] { platform, report.FormatName, report.Architecture, Format.Exact(report.Size) }.Where(item => !string.IsNullOrEmpty(item)));
            Enter(Page.Analysis);
        }

        private string Eligibility()
        {
            if (report == null) return "";
            RecompileProfile profile = SelectedProfile;
            RecompileProfile detected = RecompileProfile.Detect(report);
            if (profile != null && detected != null && profile != detected)
                return L.F("O arquivo foi identificado como {0}. Volte e selecione a plataforma detectada.", detected.Name);
            if (profile != null && profile.RequiredArchitecture == null)
                return profile.Description;
            if (!report.CanTranslate)
                return L.T("Este arquivo pode ser inspecionado. Para recompilar, selecione um executável com código compatível e acessível.");
            if (profile != null && profile.RequiredArchitecture != report.Architecture)
                return L.F("O executável usa {0}. Volte e selecione a plataforma correspondente.", report.Architecture);
            return null;
        }

        private async Task Analyze()
        {
            var options = new RecompileOptions(startAddress.Text, indirectAddresses.Text, mapElf.IsChecked == true);
            string issue = options.Validate(report.EntryAddress.HasValue);
            if (issue != null) {
                Status(issue, true);
                return;
            }
            await Work(L.T("Traduzindo as instruções e analisando o fluxo…"), async () => {
                plan = await source.Analyze(engine, options);
                validatedOptions = options;
                UpdateAnalysis();
                Status(L.T("Escolha a saída para o programa analisado."), false);
            });
        }

        private void InvalidatePlan()
        {
            plan = null;
            validatedOptions = null;
            savedPath = null;
            if (page == Page.Analysis) {
                UpdateAnalysis();
                Status("", false);
            }
        }

        private void UpdateAnalysis()
        {
            if (cartridge != null) {
                UpdateCartridgeAnalysis();
                UpdateNext();
                return;
            }
            Find<Border>("N64StaticPanel").Visibility = Visibility.Collapsed;
            string issue = Eligibility();
            Find<StackPanel>("AnalysisOptions").Visibility = issue == null ? Visibility.Visible : Visibility.Collapsed;
            Find<UniformGrid>("AnalysisMetrics").Visibility = plan == null ? Visibility.Collapsed : Visibility.Visible;
            Find<DockPanel>("RuntimePanel").Visibility = plan == null ? Visibility.Collapsed : Visibility.Visible;
            Find<TextBlock>("AnalysisState").Text = plan != null ? L.T("Fluxo validado")
                : issue != null ? L.T("Revisar compatibilidade") : L.T("Endereço e fluxo do programa");
            Find<TextBlock>("AnalysisHint").Text = issue ?? (plan != null
                ? L.F("A análise cobriu as instruções alcançáveis a partir de {0}.", AddressText(plan.Entry))
                : report.EntryAddress.HasValue
                    ? L.T("O endereço do cabeçalho foi preenchido. Informe destinos indiretos conhecidos quando o código exigir.")
                    : L.T("Informe o endereço inicial do código. Consulte os segmentos na análise avançada se precisar."));
            string evidence = string.Join(Environment.NewLine, report.Evidence ?? new string[0]);
            ShowTechnical(evidence, false);
            if (plan != null) {
                Find<TextBlock>("InstructionCount").Text = plan.Instructions.ToString("N0", Format.Culture);
                Find<TextBlock>("BlockCount").Text = plan.Blocks.ToString("N0", Format.Culture);
                Find<TextBlock>("CallCount").Text = (plan.DirectCalls + plan.IndirectCalls).ToString("N0", Format.Culture);
                Find<TextBlock>("RuntimeNote").Text = L.T("Runtime de CPU · pilha verificada")
                    + (plan.MappedSegments > 0 ? " · " + Format.Count(plan.MappedSegments, "segmento ELF", "segmentos ELF") : "")
                    + " · " + Format.Count(plan.IndirectCalls + plan.IndirectJumps, "transferência indireta", "transferências indiretas");
            }
            UpdateNext();
        }

        private void ShowTechnical(string content, bool expand)
        {
            var details = Find<Expander>("TechnicalPanel");
            Find<TextBox>("TechnicalText").Text = content;
            details.Visibility = string.IsNullOrWhiteSpace(content) ? Visibility.Collapsed : Visibility.Visible;
            details.IsExpanded = expand;
            if (expand) details.BringIntoView();
        }

        private string CompilerFor(RecompileOutput output)
        {
            if (output == null || !output.NeedsCompiler) return null;
            if (compilerPath == null)
                return output.Verb == "llvm" ? automaticClang : automaticCompiler;
            string name = Path.GetFileNameWithoutExtension(compilerPath);
            bool clang = RecompileCompiler.IsClang(compilerPath);
            bool suitable = clang || output.Verb == "build" && (name.Equals("cl", StringComparison.OrdinalIgnoreCase)
                || name.Equals("clang-cl", StringComparison.OrdinalIgnoreCase));
            return suitable && File.Exists(compilerPath) ? compilerPath : null;
        }

        private void UpdateExport()
        {
            if (page != Page.Export) return;
            bool game = cartridge != null;
            Find<StackPanel>("GbaExport").Visibility = game ? Visibility.Visible : Visibility.Collapsed;
            outputs.Visibility = game ? Visibility.Collapsed : Visibility.Visible;
            Find<Button>("PlayGbaOutput").Visibility = game ? Visibility.Visible : Visibility.Collapsed;
            Find<TextBlock>("GbaResult").Visibility = game ? Visibility.Visible : Visibility.Collapsed;
            if (game) {
                UpdateGameExport();
                UpdateNext();
                return;
            }
            Find<TextBlock>("ExportTitle").Text = L.T("Escolha a saída");
            var output = SelectedOutput;
            if (output == null) return;
            string compiler = CompilerFor(output);
            Find<TextBlock>("ExportSource").Text = source.Name + " · " + report.Architecture + " · " + L.F("entrada {0}", AddressText(plan.Entry));
            Find<Border>("CompilerPanel").Visibility = output.NeedsCompiler ? Visibility.Visible : Visibility.Collapsed;
            Find<Button>("UsePathCompiler").Visibility = compilerPath == null ? Visibility.Collapsed : Visibility.Visible;
            Find<TextBlock>("CompilerState").Text = compiler != null ? L.F("{0} selecionado", Path.GetFileName(compiler)) : L.T("Escolha um compilador local");
            var hint = Find<TextBlock>("CompilerHint");
            hint.Text = compiler ?? (output.Verb == "llvm" ? L.T("A exportação LLVM requer o executável clang.exe.")
                : L.T("Selecione o Clang ou o MSVC em um ambiente de compilação configurado."));
            hint.TextWrapping = compiler == null ? TextWrapping.Wrap : TextWrapping.NoWrap;
            hint.ToolTip = compiler ?? hint.Text;
            UpdateNext();
        }

        private async Task SaveOutput()
        {
            if (cartridge != null) {
                await SaveGameOutput();
                return;
            }
            var output = SelectedOutput;
            var picker = new SaveFileDialog {
                Title = output.Action,
                Filter = output.Filter,
                DefaultExt = output.Extension,
                FileName = Path.GetFileNameWithoutExtension(source.Name) + L.T("-recompilado") + output.Extension,
                OverwritePrompt = false
            };
            if (picker.ShowDialog(window) == true) await ExportTo(picker.FileName);
        }

        private Task ExportTo(string destination)
        {
            var output = SelectedOutput;
            string compiler = CompilerFor(output);
            Find<TextBox>("ExportError").Visibility = Visibility.Collapsed;
            return Work(output.Verb == "source" ? L.T("Gerando código C…") : L.F("Compilando para {0}…", output.Name), async () => {
                if (File.Exists(destination) || Directory.Exists(destination))
                    throw new IOException(L.T("Já existe um arquivo ou pasta nesse caminho. Escolha um destino novo."));
                await source.Run(engine, output.Verb, validatedOptions, destination, compiler);
                savedPath = destination;
                Find<TextBlock>("ResultName").Text = Path.GetFileName(destination);
                var path = Find<TextBlock>("ResultPath");
                path.Text = destination;
                path.ToolTip = destination;
                Find<Border>("ResultPanel").Visibility = Visibility.Visible;
                Status(L.T("Arquivo salvo."), false);
            });
        }

        private void Enter(Page stage)
        {
            page = stage;
            stepLabels[(int)Page.Export].Text = stage != Page.Origin && cartridge != null
                ? L.T("3   Menu e executável") : L.T("3   Exportar");
            for (int i = 0; i < pages.Length; i++) {
                pages[i].Visibility = i == (int)page ? Visibility.Visible : Visibility.Collapsed;
                steps[i].SetResourceReference(Border.BackgroundProperty, i == (int)page ? "B.AccentSoft" : "B.Chrome");
                steps[i].SetResourceReference(Border.BorderBrushProperty, i == (int)page ? "B.Accent" : "B.Border");
                stepLabels[i].SetResourceReference(TextBlock.ForegroundProperty, i <= (int)page ? "B.Text" : "B.TextMuted");
            }
            Status("", false);
            if (stage == Page.Origin) UpdateOrigin();
            if (stage == Page.Analysis) UpdateAnalysis();
            if (stage == Page.Export) {
                Find<Border>("ResultPanel").Visibility = savedPath != null ? Visibility.Visible : Visibility.Collapsed;
                Find<TextBox>("ExportError").Visibility = Visibility.Collapsed;
                UpdateExport();
            }
            Find<ScrollViewer>("WizardScroll").ScrollToTop();
            UpdateNext();
        }

        private void UpdateNext()
        {
            Find<Button>("GoBack").IsEnabled = !busy && page != Page.Origin;
            var output = SelectedOutput;
            bool game = cartridge != null;
            bool valid = page == Page.Origin ? source != null : page == Page.Analysis ? Eligibility() == null
                : output != null && (!output.NeedsCompiler || CompilerFor(output) != null);
            if (game && page == Page.Analysis) valid = CartridgeMatches;
            if (game && page == Page.Export) valid = GameSettings() != null;
            next.IsEnabled = !busy && valid;
            next.Content = page == Page.Origin ? L.T("_Analisar origem") : page == Page.Analysis
                ? plan == null ? L.T("Analisar _fluxo") : L.T("_Escolher saída") : output == null ? L.T("Exportar") : output.Action + "…";
            if (game && page == Page.Analysis) next.Content = L.T("Personalizar _menu");
            if (game && page == Page.Export) next.Content = L.T("_Gerar executável…");
        }

        private async Task Work(string heading, Func<Task> operation)
        {
            if (busy) return;
            busy = true;
            var scroll = Find<ScrollViewer>("WizardScroll");
            var progress = Find<ProgressBar>("BusyProgress");
            scroll.IsEnabled = false;
            progress.Visibility = Visibility.Visible;
            progress.IsIndeterminate = true;
            Find<Button>("CancelWork").Visibility = Visibility.Visible;
            Status(heading, false);
            UpdateNext();
            try {
                await operation();
            } catch (OperationCanceledException) {
                Status(L.T("Operação cancelada."), false);
            } catch (Exception error) {
                string message = Studio.Clean(error.Message);
                if (page == Page.Analysis) {
                    ShowTechnical(message, true);
                    Status(L.T("A análise não pôde ser concluída. Confira os detalhes técnicos."), true);
                } else if (page == Page.Export) {
                    var log = Find<TextBox>("ExportError");
                    log.Text = message;
                    log.Visibility = Visibility.Visible;
                    Status(L.T("A exportação falhou. Confira o diagnóstico."), true);
                } else {
                    Status(message, true);
                }
            } finally {
                busy = false;
                scroll.IsEnabled = true;
                progress.IsIndeterminate = false;
                progress.Visibility = Visibility.Collapsed;
                Find<Button>("CancelWork").Visibility = Visibility.Collapsed;
                UpdateNext();
            }
        }

        private void Status(string message, bool error)
        {
            status.Text = message;
            status.ToolTip = message;
            status.SetResourceReference(TextBlock.ForegroundProperty, error ? "B.Danger" : "B.TextMuted");
        }

        private static string AddressText(ulong address) { return "0x" + address.ToString("x", CultureInfo.InvariantCulture); }
        private T Find<T>(string name) where T : class { return Prompt.Find<T>(window, name); }
    }
}
