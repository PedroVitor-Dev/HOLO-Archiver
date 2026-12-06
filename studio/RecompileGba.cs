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
    internal sealed class GbaCartridge
    {
        [DataMember(Name = "title")] public string Title { get; set; }
        [DataMember(Name = "game_code")] public string Code { get; set; }
        [DataMember(Name = "revision")] public byte Revision { get; set; }
        [DataMember(Name = "size")] public ulong Size { get; set; }
    }

    [DataContract]
    internal sealed class GbaBuildReport
    {
        [DataMember(Name = "blocks")] public ulong Blocks { get; set; }
        [DataMember(Name = "checked_frames")] public uint CheckedFrames { get; set; }
    }

    internal sealed class GbaBuildSettings
    {
        internal string Backend, Compiler, Title, Subtitle, PlayLabel, Palette, Artwork;
    }

    internal sealed partial class RecompileWizard
    {
        private GbaCartridge gbaCartridge;
        private RecompileSource menuSource;
        private GbaMenuLook gbaPreview;
        private string gbaArtwork;
        private string gbaBackend, gbaCompiler;
        private int gbaProgress;
        private string gbaPhase;
        private Stopwatch gbaClock;

        private bool GbaPlatformMatches { get { return SelectedProfile == null || SelectedProfile == RecompileProfile.All[0]; } }

        private void WireGba()
        {
            gbaPreview = new GbaMenuLook();
            gbaPreview.Root.Width = GbaMenuLook.PreviewWidth;
            gbaPreview.Root.Height = GbaMenuLook.PreviewHeight;
            gbaPreview.Status.Text = "Selecione a ROM original para jogar.";
            Find<ContentControl>("GbaPreview").Content = gbaPreview.Root;
            var palettes = Find<ListBox>("GbaPalette");
            palettes.ItemsSource = GbaPalette.All;
            palettes.SelectedIndex = 0;
            palettes.SelectionChanged += (s, e) => GbaMenuChanged();
            foreach (string name in new[] { "GbaTitle", "GbaSubtitle", "GbaPlayLabel" })
                Find<TextBox>(name).TextChanged += (s, e) => GbaMenuChanged();
            Find<Button>("PickGbaBackend").Click += (s, e) => {
                string file = PickGbaTool("Motor de recompilação GBA", "Motor do HOLO|holo-gba-recomp.exe|Executável Windows|*.exe");
                if (file == null) return;
                gbaBackend = file;
                UpdateExport();
            };
            Find<Button>("PickGbaCompiler").Click += (s, e) => {
                string file = PickGbaTool("Compilador Clang local", "Clang|clang.exe;clang-*.exe|Executável Windows|*.exe");
                if (file == null) return;
                gbaCompiler = file;
                UpdateExport();
            };
            Find<Button>("PlayGbaOutput").Click += (s, e) => OpenGbaOutput();
            Find<Button>("PickGbaArtwork").Click += (s, e) => PickGbaArtwork();
            Find<Button>("ClearGbaArtwork").Click += (s, e) => SetGbaArtwork(null);
        }

        private async Task InspectGba()
        {
            gbaCartridge = await source.InspectGba(engine);
            report = null;
            plan = null;
            savedPath = null;
            if (menuSource != source) {
                Find<TextBox>("GbaTitle").Text = string.IsNullOrWhiteSpace(gbaCartridge.Title) ? "Jogo de Game Boy Advance" : gbaCartridge.Title;
                Find<TextBox>("GbaSubtitle").Clear();
                Find<TextBox>("GbaPlayLabel").Text = "Jogar";
                Find<ListBox>("GbaPalette").SelectedIndex = 0;
                SetGbaArtwork(null);
                menuSource = source;
            }
            Find<TextBlock>("AnalysisTitle").Text = gbaCartridge.Title.Length == 0 ? source.Name : gbaCartridge.Title;
            Find<TextBlock>("AnalysisSource").Text = GbaCartridgeDescription();
            GbaMenuChanged();
        }

        private string GbaCartridgeDescription()
        {
            return string.Join(" · ", "Game Boy Advance", string.IsNullOrEmpty(gbaCartridge.Code) ? "Sem código de jogo" : gbaCartridge.Code,
                 "Rev. " + gbaCartridge.Revision.ToString(CultureInfo.InvariantCulture), Format.Exact(gbaCartridge.Size));
        }

        private void UpdateGbaAnalysis()
        {
            Find<StackPanel>("AnalysisOptions").Visibility = Visibility.Collapsed;
            Find<UniformGrid>("AnalysisMetrics").Visibility = Visibility.Collapsed;
            Find<DockPanel>("RuntimePanel").Visibility = Visibility.Collapsed;
            Find<TextBlock>("AnalysisState").Text = GbaPlatformMatches ? "Cartucho validado" : "Plataforma divergente";
            Find<TextBlock>("AnalysisHint").Text = GbaPlatformMatches
                ? "O HOLO traduz ARM e Thumb localmente e confere a execução antes de salvar o EXE. Você já pode montar o menu."
                : "O arquivo é do Game Boy Advance. Volte e selecione esse console ou use a detecção automática.";
            ShowTechnical("Checksum do cabeçalho conferido.\nCPU ARM7TDMI · BIOS por funções de alto nível.\n"
                + "O runtime pode interpretar trechos ainda não traduzidos.", false);
        }

        private void UpdateGbaExport()
        {
            Find<TextBlock>("ExportTitle").Text = "Personalize o menu do jogo";
            Find<TextBlock>("ExportSource").Text = GbaCartridgeDescription();
            Find<Border>("CompilerPanel").Visibility = Visibility.Collapsed;
            string backend = SelectedGbaBackend(), compiler = SelectedGbaCompiler();
            ToolLabel("GbaBackendPath", backend, "Motor GBA ainda não localizado");
            ToolLabel("GbaCompilerPath", compiler, "Clang ainda não localizado");
            bool needsTools = backend == null || compiler == null;
            Find<TextBlock>("GbaToolsHint").Visibility = needsTools ? Visibility.Visible : Visibility.Collapsed;
            var tools = Find<Expander>("GbaTools");
            tools.Header = needsTools ? "Configurar ferramentas locais" : "Ferramentas locais prontas";
            if (needsTools) tools.IsExpanded = true;
        }

        private void ToolLabel(string name, string path, string missing)
        {
            var label = Find<TextBlock>(name);
            label.Text = path ?? missing;
            label.ToolTip = path;
        }

        private GbaBuildSettings GbaSettings()
        {
            string backend = SelectedGbaBackend(), compiler = SelectedGbaCompiler();
            string title = Find<TextBox>("GbaTitle").Text.Trim(), play = Find<TextBox>("GbaPlayLabel").Text.Trim();
            var palette = Find<ListBox>("GbaPalette").SelectedItem as GbaPalette;
            if (backend == null || compiler == null || title.Length == 0 || play.Length == 0 || palette == null) return null;
            return new GbaBuildSettings { Backend = backend, Compiler = compiler, Title = title, PlayLabel = play,
                Subtitle = Find<TextBox>("GbaSubtitle").Text.Trim(), Palette = palette.Id, Artwork = gbaArtwork };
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
            gbaPreview.Apply(title.Length == 0 ? "Seu jogo" : title, Find<TextBox>("GbaSubtitle").Text.Trim(),
                play.Length == 0 ? "Jogar" : play, palette);
            if (page == Page.Export && gbaCartridge != null) UpdateNext();
        }

        private void PickGbaArtwork()
        {
            var picker = new OpenFileDialog { Title = "Imagem do jogo", Filter = "Imagem PNG ou JPEG|*.png;*.jpg;*.jpeg" };
            if (picker.ShowDialog(window) == true) SetGbaArtwork(picker.FileName);
        }

        private void SetGbaArtwork(string path)
        {
            try {
                if (path == null) gbaPreview.UseArtwork(null);
                else using (var file = File.OpenRead(path)) {
                    if (file.Length > 12 * 1024 * 1024) throw new IOException("Escolha uma imagem de até 12 MiB.");
                    gbaPreview.UseArtwork(GbaMenuLook.LoadArtwork(file));
                }
                gbaArtwork = path;
                var name = Find<TextBlock>("GbaArtworkName");
                name.Text = path == null ? "Quadro automático do jogo" : Path.GetFileName(path);
                name.ToolTip = path;
                Find<Button>("ClearGbaArtwork").Visibility = path == null ? Visibility.Collapsed : Visibility.Visible;
            } catch (Exception error) {
                Status("Não foi possível abrir a imagem. " + Studio.Clean(error.Message), true);
            }
        }

        private async Task SaveGbaOutput()
        {
            var dialog = new SaveFileDialog {
                Title = "Salvar o jogo para Windows", Filter = "Executável Windows|*.exe", DefaultExt = ".exe",
                FileName = Path.GetFileNameWithoutExtension(source.Name) + "-recompilado.exe",
                OverwritePrompt = false
            };
            if (dialog.ShowDialog(window) == true) await ExportGba(dialog.FileName);
        }

        private Task ExportGba(string destination)
        {
            GbaBuildSettings settings = GbaSettings();
            if (settings == null) return Task.FromResult(false);
            gbaProgress = 0;
            Find<Border>("ResultPanel").Visibility = Visibility.Collapsed;
            Find<TextBox>("ExportError").Visibility = Visibility.Collapsed;
            savedPath = null;
            return Work("Preparando a recompilação GBA…", async () => {
                var bar = Find<ProgressBar>("BusyProgress");
                bar.IsIndeterminate = false;
                bar.Value = 0;
                gbaPhase = "Preparando a recompilação GBA";
                gbaClock = Stopwatch.StartNew();
                var timer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
                timer.Tick += (s, e) => RenderGbaProgress();
                timer.Start();
                GbaBuildReport result;
                try { result = await source.BuildGba(engine, destination, settings, ShowGbaProgress); }
                finally { timer.Stop(); }
                savedPath = destination;
                Find<TextBlock>("ResultName").Text = Path.GetFileName(destination);
                var path = Find<TextBlock>("ResultPath");
                path.Text = destination;
                path.ToolTip = destination;
                Find<TextBlock>("GbaResult").Text = result.Blocks.ToString("N0", Format.Culture) + " blocos nativos · "
                    + result.CheckedFrames.ToString("N0", Format.Culture) + " quadros conferidos";
                var panel = Find<Border>("ResultPanel");
                panel.Visibility = Visibility.Visible;
                panel.BringIntoView();
                Status("Executável salvo. O menu pode ser aberto agora.", false);
            });
        }

        private bool ShowGbaProgress(string line)
        {
            if (!line.StartsWith("gba-progress\t", StringComparison.Ordinal)) return false;
            string[] parts = line.Split('\t');
            int percent;
            if (parts.Length != 4 || !int.TryParse(parts[1], NumberStyles.None, CultureInfo.InvariantCulture, out percent)
                || percent < gbaProgress || percent > 100) return true;
            string phase;
            switch (parts[2]) {
                case "prepare": phase = "Conferindo a ROM e as ferramentas locais"; break;
                case "profile": phase = "Mapeando código da ROM e da memória do GBA"; break;
                case "analyze": phase = "Analisando o fluxo ARM e Thumb"; break;
                case "translate": phase = "Traduzindo para C" + (parts[3].Length == 0 ? "" : " · " + parts[3] + " unidades geradas"); break;
                case "compile": phase = "Compilando código nativo" + (parts[3].Length == 0 ? "" : " · " + parts[3] + " unidades"); break;
                case "link": phase = "Vinculando a tradução nativa"; break;
                case "verify": phase = "Conferindo os quadros e a execução nativa"; break;
                case "art": phase = "Preparando a capa e o ícone"; break;
                case "menu": phase = "Gerando o menu personalizado"; break;
                case "publish": phase = "Salvando o executável"; break;
                case "ready": phase = "Recompilação concluída"; break;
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
                Status("O jogo não pôde ser aberto. " + Studio.Clean(error.Message), true);
            }
        }
    }
}
