using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

namespace HoloStudio
{
    internal sealed partial class Studio
    {
        private Task PickReverseFile()
        {
            if (busy) return Done;
            var picker = new OpenFileDialog {
                Title = "Escolha um jogo ou binário para analisar",
                Filter = "Jogos e executáveis|*.elf;*.bin;*.self;*.sprx;*.pkg;*.nro;*.nso;*.nsp;*.xci;*.nca;*.iso;*.exe;*.dll|Todos os arquivos|*.*"
            };
            if (picker.ShowDialog(Window) == true)
                ReverseWorkspace.Show(Window, engine.Executable, picker.FileName, null);
            return Done;
        }

        private Task PickReverseFolder()
        {
            if (busy) return Done;
            string path = Shell.PickFolder(Window, "Escolha uma pasta de jogo de PS3", null);
            if (path != null)
                ReverseWorkspace.Show(Window, engine.Executable, path, null);
            return Done;
        }

        private Task ReverseSelection()
        {
            var selected = Selected();
            if (Archive != null && !Archive.External && selected.Count == 1 && !selected[0].IsDirectory)
                return ReverseEntry(selected[0]);
            return PickReverseFile();
        }

        private Task ReverseEntry(Item item)
        {
            if (!busy && Archive != null && !Archive.External)
                ReverseWorkspace.Show(Window, engine.Executable, Archive.File, item.Path);
            return Done;
        }
    }

    [DataContract]
    internal sealed class ReverseReport
    {
        [DataMember(Name = "name")] public string Name { get; set; }
        [DataMember(Name = "format")] public string FormatName { get; set; }
        [DataMember(Name = "confidence")] public string Confidence { get; set; }
        [DataMember(Name = "architecture")] public string Architecture { get; set; }
        [DataMember(Name = "size")] public ulong Size { get; set; }
        [DataMember(Name = "entry_address")] public ulong? EntryAddress { get; set; }
        [DataMember(Name = "sample_bytes")] public int SampleBytes { get; set; }
        [DataMember(Name = "sample_entropy")] public double Entropy { get; set; }
        [DataMember(Name = "evidence")] public string[] Evidence { get; set; }
        [DataMember(Name = "regions")] public ReverseRegion[] Regions { get; set; }
        [DataMember(Name = "can_translate")] public bool CanTranslate { get; set; }
        [DataMember(Name = "can_map_elf")] public bool CanMapElf { get; set; }
    }

    [DataContract]
    internal sealed class ReverseRegion
    {
        [DataMember(Name = "name")] public string Name { get; set; }
        [DataMember(Name = "offset")] public ulong? Offset { get; set; }
        [DataMember(Name = "address")] public ulong? Address { get; set; }
        [DataMember(Name = "stored_size")] public ulong StoredBytes { get; set; }
        [DataMember(Name = "executable")] public bool Executable { get; set; }
        [DataMember(Name = "compressed")] public bool Compressed { get; set; }

        public string FileOffset { get { return Offset.HasValue ? "0x" + Offset.Value.ToString("x") : "—"; } }
        public string VirtualAddress { get { return Address.HasValue ? "0x" + Address.Value.ToString("x") : "—"; } }
        public string StoredSize { get { return Offset.HasValue ? Format.Exact(StoredBytes) : "—"; } }
        public string Kind { get { return Compressed ? "Comprimida" : Executable ? "Executável" : "Dados"; } }
    }

    internal sealed partial class ReverseWorkspace
    {
        private const uint HexPage = 1024;
        private readonly Window window;
        private readonly Engine engine;
        private readonly string path, entry;
        private readonly TabControl tabs;
        private readonly ListView regions;
        private readonly TextBox hexOffset, stringsOffset, address, compiler;
        private readonly TextBlock status;
        private readonly Button regionHex, regionExtract, cancel;
        private ReverseReport report;
        private bool busy;

        internal static void Show(Window owner, string executable, string path, string entry)
        {
            using (var engine = new Engine(executable))
                new ReverseWorkspace(owner, engine, path, entry).window.ShowDialog();
        }

        private ReverseWorkspace(Window owner, Engine engine, string path, string entry)
        {
            this.engine = engine;
            this.path = path;
            this.entry = entry;
            window = Theme.LoadWindow("ReverseDialog.xaml");
            window.Owner = owner;
            tabs = Find<TabControl>("ReverseTabs");
            regions = Find<ListView>("Regions");
            status = Find<TextBlock>("ReverseStatus");
            hexOffset = Find<TextBox>("HexOffset");
            stringsOffset = Find<TextBox>("StringsOffset");
            address = Find<TextBox>("RoutineAddress");
            compiler = Find<TextBox>("CompilerPath");
            regionHex = Find<Button>("RegionHex");
            regionExtract = Find<Button>("RegionExtract");
            cancel = Find<Button>("ReverseCancel");
            Find<TextBlock>("ReverseName").Text = entry ?? Path.GetFileName(path.TrimEnd(Path.DirectorySeparatorChar));
            Find<TabItem>("CodeTab").IsEnabled = false;
            regions.SelectionChanged += (s, e) => RegionButtons();
            window.Loaded += async (s, e) => await Work("Lendo cabeçalhos…", Inspect);
            window.Closing += (s, e) => {
                if (!busy) return;
                e.Cancel = true;
                engine.Cancel();
            };
            cancel.Click += (s, e) => engine.Cancel();
            Find<Button>("ReverseClose").Click += (s, e) => window.Close();
            regionHex.Click += async (s, e) => {
                var selected = (ReverseRegion)regions.SelectedItem;
                tabs.SelectedItem = Find<TabItem>("HexTab");
                hexOffset.Text = selected.FileOffset;
                await Hex(0);
            };
            regionExtract.Click += async (s, e) => {
                var file = Save("Exportar região", "Dados binários|*.bin|Todos os arquivos|*.*", "regiao.bin");
                if (file != null) await Work("Exportando região…", async () => {
                    await Read("extract-region", regions.SelectedIndex.ToString(CultureInfo.InvariantCulture), file);
                    status.Text = "Região salva em " + file;
                });
            };
            Find<Button>("HexRead").Click += async (s, e) => await Hex(0);
            Find<Button>("HexPrevious").Click += async (s, e) => await Hex(-1);
            Find<Button>("HexNext").Click += async (s, e) => await Hex(1);
            Find<Button>("StringsRead").Click += async (s, e) => await Work("Lendo strings…", async () => {
                string text = await Read("strings", "--offset", stringsOffset.Text.Trim());
                Find<TextBox>("StringsContent").Text = text.Length == 0 ? "Nenhuma string ASCII na página." : text;
                status.Text = "Leitura concluída.";
            });
            Find<Button>("AssemblyRead").Click += async (s, e) => await ReadRoutine("disassemble");
            Find<Button>("DecompileRead").Click += async (s, e) => await ReadRoutine("decompile");
            Find<Button>("DecompileExport").Click += async (s, e) => await SaveRoutine(false);
            Find<Button>("RecompileSave").Click += async (s, e) => await SaveRoutine(true);
            Find<Button>("CompilerBrowse").Click += (s, e) => BrowseCompiler(compiler);
            WireProgram();
        }

        private async Task Inspect()
        {
            string json = await Read("inspect", "--json");
            using (var stream = new MemoryStream(Encoding.UTF8.GetBytes(json)))
                report = (ReverseReport)new DataContractJsonSerializer(typeof(ReverseReport)).ReadObject(stream);
            string confidence;
            switch (report.Confidence) {
                case "structural": confidence = "estrutura verificada"; break;
                case "signature": confidence = "assinatura"; break;
                case "hint": confidence = "pista pela extensão"; break;
                default: confidence = "formato desconhecido"; break;
            }
            TextBlock heading = Find<TextBlock>("ReverseName");
            int separator = report.Name.LastIndexOfAny(new[] { '/', '\\' });
            heading.Text = report.Name.Substring(separator + 1);
            heading.ToolTip = report.Name;
            Find<TextBlock>("ReverseSummary").Text = report.FormatName + " · " + confidence
                + (report.Architecture == null ? "" : " · " + report.Architecture) + " · " + Format.Exact(report.Size);
            string evidence = string.Join(Environment.NewLine, report.Evidence);
            if (report.EntryAddress.HasValue)
                evidence += Environment.NewLine + "Endereço de entrada 0x" + report.EntryAddress.Value.ToString("x");
            evidence += Environment.NewLine + "Entropia da amostra " + report.Entropy.ToString("F2", Format.Culture)
                + " bits/byte em " + Format.Exact((ulong)report.SampleBytes);
            Find<TextBlock>("Evidence").Text = evidence.TrimStart();
            regions.ItemsSource = report.Regions;
            if (report.Regions.Length != 0) regions.SelectedIndex = 0;
            Find<TabItem>("CodeTab").IsEnabled = report.CanTranslate;
            Find<TabItem>("ProgramTab").IsEnabled = report.CanTranslate;
            Find<CheckBox>("ProgramMapElf").IsEnabled = report.CanMapElf;
            status.Text = report.Regions.Length == 0
                ? "Use Hexadecimal ou Strings para explorar os bytes."
                : "Selecione uma região para inspecionar ou exportar.";
        }

        private void RegionButtons()
        {
            var selected = regions.SelectedItem as ReverseRegion;
            regionHex.IsEnabled = regionExtract.IsEnabled = selected != null && selected.Offset.HasValue;
        }

        private Task Hex(int direction)
        {
            return Work("Lendo bytes…", async () => {
                ulong offset;
                string value = hexOffset.Text.Trim();
                bool hex = value.StartsWith("0x", StringComparison.OrdinalIgnoreCase);
                if (!ulong.TryParse(hex ? value.Substring(2) : value, hex ? NumberStyles.AllowHexSpecifier : NumberStyles.None,
                    CultureInfo.InvariantCulture, out offset) || offset > report.Size)
                    throw new IOException("Informe um offset dentro do arquivo, em decimal ou com prefixo 0x.");
                if (direction < 0) offset = offset < HexPage ? 0 : offset - HexPage;
                if (direction > 0 && report.Size - offset > HexPage) offset += HexPage;
                hexOffset.Text = "0x" + offset.ToString("x");
                string text = await Read("hex", "--offset", hexOffset.Text, "--length", HexPage.ToString(CultureInfo.InvariantCulture));
                Find<TextBox>("HexContent").Text = text.Length == 0 ? "Fim do arquivo." : text;
                status.Text = "Leitura concluída.";
            });
        }

        private Task ReadRoutine(string command)
        {
            return Work(command == "decompile" ? "Traduzindo para C…" : "Desmontando instruções…", async () => {
                TextBox code = Find<TextBox>("CodeContent");
                code.Clear();
                code.Text = await Read(command, "--address", address.Text.Trim());
                status.Text = "Código gerado para o endereço informado.";
            });
        }

        private async Task SaveRoutine(bool objectFile)
        {
            string output = objectFile
                ? Save("Salvar objeto recompilado", "Objeto COFF|*.obj", "rotina.obj")
                : Save("Salvar código C", "Código C|*.c", "rotina.c");
            if (output == null) return;
            var arguments = new List<string> { output, "--address", address.Text.Trim() };
            if (objectFile && !string.IsNullOrWhiteSpace(compiler.Text)) {
                arguments.Add("--compiler");
                arguments.Add(compiler.Text.Trim());
            }
            await Work(objectFile ? "Recompilando a função…" : "Exportando código C…", async () => {
                await Read(objectFile ? "recompile" : "decompile", arguments.ToArray());
                status.Text = (objectFile ? "Objeto salvo em " : "Código C salvo em ") + output;
            });
        }

        private string Save(string title, string filter, string name)
        {
            var picker = new SaveFileDialog { Title = title, Filter = filter, FileName = name, OverwritePrompt = false };
            return picker.ShowDialog(window) == true ? picker.FileName : null;
        }

        private Task<string> Read(string command, params string[] options)
        {
            var arguments = new List<string> { "reverse", command, path };
            arguments.AddRange(options);
            return ReadReverse(arguments);
        }

        private Task<string> ReadReverse(List<string> arguments)
        {
            if (entry == null)
                return engine.Read(arguments.ToArray());
            arguments.Add("--entry");
            arguments.Add(entry);
            return engine.Read(Paths.Reader(arguments.ToArray()));
        }

        private async Task Work(string message, Func<Task> action)
        {
            if (busy) return;
            busy = true;
            status.Text = message;
            tabs.IsEnabled = false;
            cancel.Visibility = Visibility.Visible;
            try {
                await action();
            } catch (OperationCanceledException) {
                status.Text = "Operação cancelada.";
            } catch (Exception error) {
                status.Text = error.Message;
            } finally {
                cancel.Visibility = Visibility.Collapsed;
                tabs.IsEnabled = report != null;
                busy = false;
            }
        }

        private T Find<T>(string name) where T : class { return Prompt.Find<T>(window, name); }
    }
}
