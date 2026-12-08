using Microsoft.Win32;
using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Runtime.Serialization;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Threading;

namespace HoloStudio
{
    [DataContract]
    internal sealed class GameCartridge
    {
        [DataMember(Name = "title")] public string Title { get; set; }
        [DataMember(Name = "game_code")] public string Code { get; set; }
        [DataMember(Name = "revision")] public byte Revision { get; set; }
        [DataMember(Name = "size")] public ulong Size { get; set; }
        [DataMember(Name = "byte_order")] public string ByteOrder { get; set; }
    }

    [DataContract]
    internal sealed class GameBuildReport
    {
        [DataMember(Name = "blocks")] public ulong Blocks { get; set; }
        [DataMember(Name = "checked_frames")] public uint CheckedFrames { get; set; }
    }

    [DataContract]
    internal sealed class N64StaticReport
    {
        [DataMember(Name = "files")] public int Files { get; set; }
    }

    internal sealed class GameBuildSettings
    {
        internal string Backend, Compiler, Title, Subtitle, PlayLabel, Palette, Artwork;
        internal bool Nintendo64;
    }

    internal sealed partial class RecompileWizard
    {
        private GameCartridge cartridge;
        private bool nintendo64;
        private RecompileSource menuSource;
        private GbaMenuLook gbaPreview;
        private string gbaArtwork;
        private string gbaBackend, gbaCompiler, n64Runtime, n64Core;
        private int gbaProgress;
        private string gbaPhase;
        private Stopwatch gbaClock;

        private bool CartridgeMatches { get { return SelectedProfile == null || SelectedProfile == RecompileProfile.All[nintendo64 ? 1 : 0]; } }
        private string ConsoleName { get { return nintendo64 ? "Nintendo 64" : "Game Boy Advance"; } }

        private void WireGba()
        {
            gbaPreview = new GbaMenuLook();
            gbaPreview.Root.Width = GbaMenuLook.PreviewWidth;
            gbaPreview.Root.Height = GbaMenuLook.PreviewHeight;
            gbaPreview.Status.Text = L.T("Selecione a ROM original para jogar.");
            Find<ContentControl>("GbaPreview").Content = gbaPreview.Root;
            var palettes = Find<ListBox>("GbaPalette");
            palettes.ItemsSource = GbaPalette.All;
            palettes.SelectedIndex = 0;
            palettes.SelectionChanged += (s, e) => GbaMenuChanged();
            foreach (string name in new[] { "GbaTitle", "GbaSubtitle", "GbaPlayLabel" })
                Find<TextBox>(name).TextChanged += (s, e) => GbaMenuChanged();
            Find<Button>("PickGbaBackend").Click += (s, e) => {
                string file = nintendo64
                    ? PickGbaTool(L.T("Runtime do Nintendo 64"), L.Filter("Runtime do HOLO|holo-n64-runtime.exe|Executável Windows|*.exe"))
                    : PickGbaTool(L.T("Motor de recompilação GBA"), L.Filter("Motor do HOLO|holo-gba-recomp.exe|Executável Windows|*.exe"));
                if (file == null) return;
                if (nintendo64) n64Runtime = file; else gbaBackend = file;
                UpdateExport();
            };
            Find<Button>("PickGbaCompiler").Click += (s, e) => {
                string file = nintendo64
                    ? PickGbaTool(L.T("Núcleo Mupen64Plus-Next"), L.Filter("Mupen64Plus-Next|mupen64plus_next_libretro.dll|Biblioteca Windows|*.dll"))
                    : PickGbaTool(L.T("Compilador Clang local"), L.Filter("Clang|clang.exe;clang-*.exe|Executável Windows|*.exe"));
                if (file == null) return;
                if (nintendo64) n64Core = file; else gbaCompiler = file;
                UpdateExport();
            };
            Find<Button>("PlayGbaOutput").Click += (s, e) => OpenGbaOutput();
            Find<Button>("PickGbaArtwork").Click += (s, e) => PickGbaArtwork();
            Find<Button>("ClearGbaArtwork").Click += (s, e) => SetGbaArtwork(null);
            Find<Button>("ExportN64Static").Click += async (s, e) => await ExportN64Source();
        }

        private async Task InspectCartridge(bool n64)
        {
            cartridge = await source.InspectCartridge(engine, n64);
            nintendo64 = n64;
            gbaPreview.UseNintendo64(n64);
            report = null;
            plan = null;
            savedPath = null;
            if (menuSource != source) {
                Find<TextBox>("GbaTitle").Text = string.IsNullOrWhiteSpace(cartridge.Title) ? L.F("Jogo de {0}", ConsoleName) : cartridge.Title;
                Find<TextBox>("GbaSubtitle").Clear();
                Find<TextBox>("GbaPlayLabel").Text = L.T("Jogar");
                Find<ListBox>("GbaPalette").SelectedIndex = 0;
                SetGbaArtwork(null);
                menuSource = source;
            }
            Find<TextBlock>("AnalysisTitle").Text = string.IsNullOrWhiteSpace(cartridge.Title) ? source.Name : cartridge.Title;
            Find<TextBlock>("AnalysisSource").Text = CartridgeDescription();
            GbaMenuChanged();
        }

        private string CartridgeDescription()
        {
            return string.Join(" · ", ConsoleName, string.IsNullOrEmpty(cartridge.Code) ? L.T("Sem código de jogo") : cartridge.Code,
                 "Rev. " + cartridge.Revision.ToString(CultureInfo.InvariantCulture), Format.Exact(cartridge.Size));
        }

        private void UpdateCartridgeAnalysis()
        {
            Find<StackPanel>("AnalysisOptions").Visibility = Visibility.Collapsed;
            Find<UniformGrid>("AnalysisMetrics").Visibility = Visibility.Collapsed;
            Find<DockPanel>("RuntimePanel").Visibility = Visibility.Collapsed;
            Find<Border>("N64StaticPanel").Visibility = nintendo64 && CartridgeMatches ? Visibility.Visible : Visibility.Collapsed;
            Find<TextBlock>("AnalysisState").Text = CartridgeMatches ? L.T("Cartucho validado") : L.T("Plataforma divergente");
            Find<TextBlock>("AnalysisHint").Text = CartridgeMatches
                ? (nintendo64 ? L.T("O EXE roda offline com recompilação dinâmica MIPS e salva o progresso por cartucho.")
                    : L.T("O HOLO traduz ARM e Thumb localmente e confere a execução antes de salvar o EXE. Você já pode montar o menu."))
                : L.F("O arquivo é de {0}. Volte e selecione esse console ou use a detecção automática.", ConsoleName);
            ShowTechnical(nintendo64 ? L.F("VR4300 · cartucho {0}.", cartridge.ByteOrder) + "\n"
                    + L.T("O EXE usa Mupen64Plus-Next. A saída C estática do N64Recomp exige um ELF MIPS ou uma tabela de símbolos.")
                : L.T("Checksum do cabeçalho conferido.") + "\n" + L.T("CPU ARM7TDMI · BIOS por funções de alto nível.") + "\n"
                    + L.T("O runtime pode interpretar trechos ainda não traduzidos."), false);
        }

        private void UpdateGameExport()
        {
            Find<TextBlock>("ExportTitle").Text = L.T("Personalize o menu do jogo");
            Find<TextBlock>("ExportSource").Text = CartridgeDescription();
            Find<Border>("CompilerPanel").Visibility = Visibility.Collapsed;
            string backend = GameBackend(), compiler = GameCompiler();
            ToolLabel("GbaBackendPath", backend, nintendo64 ? L.T("Runtime do N64 ainda não localizado") : L.T("Motor GBA ainda não localizado"));
            ToolLabel("GbaCompilerPath", compiler, nintendo64 ? L.T("Núcleo Mupen64Plus-Next ainda não localizado") : L.T("Clang ainda não localizado"));
            Find<Button>("PickGbaBackend").Content = nintendo64 ? L.T("Escolher runtime…") : L.T("Escolher motor…");
            Find<Button>("PickGbaCompiler").Content = nintendo64 ? L.T("Escolher núcleo…") : L.T("Escolher Clang…");
            Find<TextBlock>("GbaToolsHint").Text = nintendo64
                ? L.T("Prepare o runtime e o núcleo local com tools/setup-n64.ps1.")
                : L.T("Prepare o motor com tools/setup-gba.ps1 e selecione um Clang para Windows x64.");
            bool needsTools = backend == null || compiler == null;
            Find<TextBlock>("GbaToolsHint").Visibility = needsTools ? Visibility.Visible : Visibility.Collapsed;
            var tools = Find<Expander>("GbaTools");
            tools.Header = needsTools ? L.T("Configurar ferramentas locais") : L.T("Ferramentas locais prontas");
            if (needsTools) tools.IsExpanded = true;
        }

        private void ToolLabel(string name, string path, string missing)
        {
            var label = Find<TextBlock>(name);
            label.Text = path ?? missing;
            label.ToolTip = path;
        }

        private GameBuildSettings GameSettings()
        {
            string backend = GameBackend(), compiler = GameCompiler();
            string title = Find<TextBox>("GbaTitle").Text.Trim(), play = Find<TextBox>("GbaPlayLabel").Text.Trim();
            var palette = Find<ListBox>("GbaPalette").SelectedItem as GbaPalette;
            if (backend == null || compiler == null || title.Length == 0 || play.Length == 0 || palette == null) return null;
            return new GameBuildSettings { Nintendo64 = nintendo64, Backend = backend, Compiler = compiler, Title = title, PlayLabel = play,
                Subtitle = Find<TextBox>("GbaSubtitle").Text.Trim(), Palette = palette.Id, Artwork = gbaArtwork };
        }

        private string GameBackend()
        {
            return nintendo64 ? Nintendo64Tool(n64Runtime, "HOLO_N64_RUNTIME", "holo-n64-runtime.exe") : SelectedGbaBackend();
        }

        private string GameCompiler()
        {
            return nintendo64 ? Nintendo64Tool(n64Core, "HOLO_N64_CORE", "mupen64plus_next_libretro.dll") : SelectedGbaCompiler();
        }

        private string Nintendo64Tool(string explicitPath, string variable, string fileName)
        {
            string path = explicitPath ?? Environment.GetEnvironmentVariable(variable);
            if (!string.IsNullOrWhiteSpace(path)) return File.Exists(path) ? path : null;
            path = Path.Combine(Path.GetDirectoryName(engine.Executable) ?? "", fileName);
            return File.Exists(path) ? path : null;
        }

        private string SelectedGbaBackend()
        {
            const string name = "holo-gba-recomp.exe";
            if (gbaBackend != null) return File.Exists(gbaBackend) ? gbaBackend : null;
            string configured = Environment.GetEnvironmentVariable("HOLO_GBA_BACKEND");
            if (!string.IsNullOrWhiteSpace(configured)) return File.Exists(configured) ? configured : null;
            string beside = Path.Combine(Path.GetDirectoryName(engine.Executable) ?? "", name);
            if (File.Exists(beside)) return beside;
            string local = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "HOLO", "GBA", "tools", name);
            return File.Exists(local) ? local : null;
        }

        private string SelectedGbaCompiler()
        {
            string file = gbaCompiler ?? Environment.GetEnvironmentVariable("HOLO_GBA_CC") ?? automaticClang;
            return File.Exists(file) ? file : null;
        }

        private string PickGbaTool(string title, string filter)
        {
            var dialog = new OpenFileDialog { Title = title, Filter = filter, CheckFileExists = true };
            return dialog.ShowDialog(window) == true ? dialog.FileName : null;
        }

        private void GbaMenuChanged()
        {
            var palette = Find<ListBox>("GbaPalette").SelectedItem as GbaPalette;
            if (palette == null) return;
            string title = Find<TextBox>("GbaTitle").Text.Trim(), play = Find<TextBox>("GbaPlayLabel").Text.Trim();
            gbaPreview.Apply(title.Length == 0 ? L.T("Seu jogo") : title, Find<TextBox>("GbaSubtitle").Text.Trim(),
                play.Length == 0 ? L.T("Jogar") : play, palette);
            if (page == Page.Export && cartridge != null) UpdateNext();
        }

        private void PickGbaArtwork()
        {
            var picker = new OpenFileDialog { Title = L.T("Imagem do jogo"), Filter = L.T("Imagem PNG ou JPEG") + "|*.png;*.jpg;*.jpeg" };
            if (picker.ShowDialog(window) == true) SetGbaArtwork(picker.FileName);
        }

        private void SetGbaArtwork(string path)
        {
            try {
                if (path == null) gbaPreview.UseArtwork(null);
                else using (var file = File.OpenRead(path)) {
                    if (file.Length > 12 * 1024 * 1024) throw new IOException(L.T("Escolha uma imagem de até 12 MiB."));
                    gbaPreview.UseArtwork(GbaMenuLook.LoadArtwork(file));
                }
                gbaArtwork = path;
                var name = Find<TextBlock>("GbaArtworkName");
                name.Text = path == null ? L.T("Quadro automático do jogo") : Path.GetFileName(path);
                name.ToolTip = path;
                Find<Button>("ClearGbaArtwork").Visibility = path == null ? Visibility.Collapsed : Visibility.Visible;
            } catch (Exception error) {
                Status(L.T("Não foi possível abrir a imagem.") + " " + Studio.Clean(error.Message), true);
            }
        }

        private async Task SaveGameOutput()
        {
            var dialog = new SaveFileDialog {
                Title = L.T("Salvar o jogo para Windows"), Filter = L.T("Executável Windows") + "|*.exe", DefaultExt = ".exe",
                FileName = Path.GetFileNameWithoutExtension(source.Name) + L.T("-recompilado") + ".exe",
                OverwritePrompt = false
            };
            if (dialog.ShowDialog(window) == true) await ExportGame(dialog.FileName);
        }

        private async Task ExportN64Source()
        {
            if (!nintendo64 || !CartridgeMatches || busy) return;
            var metadata = new OpenFileDialog {
                Title = L.T("Escolher metadados da recompilação estática"),
                Filter = L.T("ELF MIPS ou símbolos N64Recomp") + "|*.elf;*.toml", CheckFileExists = true
            };
            if (metadata.ShowDialog(window) != true) return;
            var output = new SaveFileDialog {
                Title = L.T("Escolher nome da pasta de fontes"), Filter = L.T("Pasta de fontes N64") + "|*.n64src", DefaultExt = ".n64src",
                FileName = Path.GetFileNameWithoutExtension(source.Name) + L.T("-fontes") + ".n64src", OverwritePrompt = false
            };
            if (output.ShowDialog(window) != true) return;
            await Work(L.T("Traduzindo o código com N64Recomp…"), async () => {
                var result = await source.BuildN64Source(engine, output.FileName, metadata.FileName);
                Status(Format.Count(result.Files, "arquivo de código gerado", "arquivos de código gerados") + " · " + output.FileName, false);
            });
        }

        private Task ExportGame(string destination)
        {
            GameBuildSettings settings = GameSettings();
            if (settings == null) return Task.FromResult(false);
            gbaProgress = 0;
            Find<Border>("ResultPanel").Visibility = Visibility.Collapsed;
            Find<TextBox>("ExportError").Visibility = Visibility.Collapsed;
            savedPath = null;
            return Work(L.F("Preparando o jogo de {0}…", ConsoleName), async () => {
                var bar = Find<ProgressBar>("BusyProgress");
                bar.IsIndeterminate = false;
                bar.Value = 0;
                gbaPhase = L.F("Preparando o jogo de {0}", ConsoleName);
                gbaClock = Stopwatch.StartNew();
                var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
                timer.Tick += (s, e) => RenderGbaProgress();
                timer.Start();
                GameBuildReport result;
                try { result = await source.BuildGame(engine, destination, settings, ShowGbaProgress); }
                finally { timer.Stop(); }
                savedPath = destination;
                Find<TextBlock>("ResultName").Text = Path.GetFileName(destination);
                var path = Find<TextBlock>("ResultPath");
                path.Text = destination;
                path.ToolTip = destination;
                Find<TextBlock>("GbaResult").Text = (nintendo64 ? L.T("Recompilação dinâmica MIPS")
                    : L.F("{0} blocos nativos", result.Blocks.ToString("N0", Format.Culture)))
                    + " · " + L.F("{0} quadros conferidos", result.CheckedFrames.ToString("N0", Format.Culture));
                var panel = Find<Border>("ResultPanel");
                panel.Visibility = Visibility.Visible;
                panel.BringIntoView();
                Status(L.T("Executável salvo. O menu pode ser aberto agora."), false);
            });
        }

        private bool ShowGbaProgress(string line)
        {
            if (!line.StartsWith(nintendo64 ? "n64-progress\t" : "gba-progress\t", StringComparison.Ordinal)) return false;
            string[] parts = line.Split('\t');
            int percent;
            if (parts.Length != 4 || !int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out percent)
                || percent < gbaProgress || percent > 100) return true;
            string phase;
            switch (parts[2]) {
                case "prepare": phase = L.T("Conferindo a ROM e as ferramentas locais"); break;
                case "profile": phase = L.T("Mapeando código da ROM e da memória do GBA"); break;
                case "analyze": phase = L.T("Analisando o fluxo ARM e Thumb"); break;
                case "translate": phase = L.T("Traduzindo para C") + (parts[3].Length == 0 ? "" : " · " + L.F("{0} unidades geradas", parts[3])); break;
                case "compile": phase = L.T("Compilando código nativo") + (parts[3].Length == 0 ? "" : " · " + L.F("{0} unidades", parts[3])); break;
                case "link": phase = L.T("Vinculando a tradução nativa"); break;
                case "verify": phase = L.T("Conferindo os quadros e a execução nativa"); break;
                case "art": phase = L.T("Preparando a capa e o ícone"); break;
                case "menu": phase = L.T("Gerando o menu personalizado"); break;
                case "publish": phase = L.T("Salvando o executável"); break;
                case "ready": phase = L.T("Recompilação concluída"); break;
                default: return true;
            }
            gbaProgress = percent;
            gbaPhase = phase;
            Find<ProgressBar>("BusyProgress").Value = percent;
            RenderGbaProgress();
            return true;
        }

        private void RenderGbaProgress()
        {
            Status(gbaProgress.ToString(CultureInfo.InvariantCulture) + "% · " + gbaPhase + " · "
                + gbaClock.Elapsed.ToString(@"hh\:mm\:ss", CultureInfo.InvariantCulture), false);
        }

        private void OpenGbaOutput()
        {
            if (savedPath == null || !File.Exists(savedPath)) return;
            try {
                var args = source.Entry == null ? Engine.Quote(source.Path) : "";
                using (Process.Start(new ProcessStartInfo(savedPath, args))) { }
            } catch (Exception error) {
                Status(L.T("O jogo não pôde ser aberto.") + " " + Studio.Clean(error.Message), true);
            }
        }
    }
}
