using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media.Imaging;

namespace HoloStudio
{
    public sealed class Row
    {
        public string Path { get; set; }
        public string Detail { get; set; }
        public string Label { get { return System.IO.Path.GetFileName(Path) + "  ·  " + Detail; } }
        public List<Row> Children { get; private set; }
        public Row() { Children = new List<Row>(); }
        internal ulong Offset;
        internal bool Directory;
    }

    internal sealed partial class Studio
    {
        private readonly Window window;
        private readonly Engine engine;
        private readonly Button open, restoreList, search, cancel;
        private readonly TextBlock archiveName, rowsTitle, previewTitle, status;
        private readonly TextBox query, preview;
        private readonly ListView rows;
        private readonly TreeView tree;
        private List<Row> entries;
        private string archive;
        private bool busy, protocolChecked;

        private Studio(Window window, Engine engine)
        {
            this.window = window;
            this.engine = engine;
            open = Control<Button>("OpenArchive");
            restoreList = Control<Button>("ShowEntries");
            search = Control<Button>("Search");
            cancel = Control<Button>("Cancel");
            archiveName = Control<TextBlock>("ArchiveName");
            rowsTitle = Control<TextBlock>("RowsTitle");
            previewTitle = Control<TextBlock>("PreviewTitle");
            status = Control<TextBlock>("Status");
            query = Control<TextBox>("Query");
            preview = Control<TextBox>("Preview");
            rows = Control<ListView>("Rows");
            tree = Control<TreeView>("Tree");
            WireActions();

            open.Click += async (sender, args) => await PickArchive();
            restoreList.Click += (sender, args) => ShowEntries();
            search.Click += async (sender, args) => await Search();
            cancel.Click += (sender, args) => engine.Cancel();
            tree.SelectedItemChanged += async (sender, args) => await SelectRow(args.NewValue as Row);
            rows.SelectionChanged += async (sender, args) => {
                var row = rows.SelectedItem as Row;
                await SelectRow(row);
            };
            query.KeyDown += async (sender, args) => {
                if (args.Key == Key.Enter) {
                    args.Handled = true;
                    await Search();
                }
            };
            window.PreviewKeyDown += async (sender, args) => {
                if (args.Key == Key.O && Keyboard.Modifiers == ModifierKeys.Control && !busy) {
                    args.Handled = true;
                    await PickArchive();
                } else if (args.Key == Key.Escape && busy && !writes) {
                    args.Handled = true;
                    engine.Cancel();
                }
            };
            window.DragOver += (sender, args) => {
                args.Effects = DroppedArchive(args) == null ? DragDropEffects.None : DragDropEffects.Copy;
                args.Handled = true;
            };
            window.Drop += async (sender, args) => {
                string path = DroppedArchive(args);
                if (path != null)
                    await OpenArchive(path);
            };
            window.Closing += (sender, args) => {
                if (busy) {
                    args.Cancel = true;
                    closeRequested = true;
                    if (!writes) engine.Cancel();
                    status.Text = "Aguardando a operação para fechar a janela.";
                }
            };
        }

        private T Control<T>(string name) where T : class
        {
            return (T)window.FindName(name);
        }

        private string DroppedArchive(DragEventArgs args)
        {
            var files = args.Data.GetData(DataFormats.FileDrop) as string[];
            return !busy && files != null && files.Length == 1
                && string.Equals(Path.GetExtension(files[0]), ".holo", StringComparison.OrdinalIgnoreCase)
                ? files[0] : null;
        }

        private async Task PickArchive()
        {
            var dialog = new OpenFileDialog { Filter = "Arquivos HOLO (*.holo)|*.holo", CheckFileExists = true };
            if (dialog.ShowDialog(window) == true)
                await OpenArchive(dialog.FileName);
        }

        private async Task OpenArchive(string path)
        {
            await Operate("Lendo as entradas…", async () => {
                await CheckProtocol();
                string output = await engine.Read(WithCache("list", path));
                var parsed = new List<Row>();
                string dictionaryStatus = null;
                foreach (string line in Lines(output)) {
                    string[] fields = line.Split('\t');
                    if (fields.Length == 3 && fields[0] == "dictionary") {
                        dictionaryStatus = fields[2];
                        continue;
                    }
                    if (fields.Length != 3 || (fields[0] != "file" && fields[0] != "dir"))
                        throw new IOException("Resposta de listagem inválida.");
                    parsed.Add(new Row {
                        Path = fields[2], Directory = fields[0] == "dir",
                        Detail = fields[0] == "dir" ? "Pasta" : fields[1]
                    });
                }
                archive = path;
                entries = parsed;
                archiveName.Text = Path.GetFileName(path);
                archiveName.ToolTip = path;
                query.Clear();
                ShowEntries();
                if (dictionaryStatus != null && dictionaryStatus != "available")
                    status.Text = "Dicionário externo indisponível. Algumas entradas podem exigir o dicionário.";
            });
        }

        private async Task Search()
        {
            string phrase = query.Text;
            if (busy || archive == null || string.IsNullOrWhiteSpace(phrase))
                return;
            await Operate("Buscando no conteúdo…", async () => {
                EngineReply hitList = await engine.Run(semantic.IsChecked == true
                    ? WithCache("search", archive, phrase, "--semantic") : WithCache("search", archive, phrase));
                if (hitList.ExitCode != 0)
                    throw new IOException(hitList.Error.Trim());
                var parsed = new List<Row>();
                foreach (string line in Lines(hitList.Output)) {
                    string[] fields = line.Split('\t');
                    ulong offset;
                    if ((fields.Length != 2 && fields.Length != 4) || !ulong.TryParse(fields[0], NumberStyles.None, CultureInfo.InvariantCulture, out offset))
                        throw new IOException("Resposta de busca inválida.");
                    parsed.Add(new Row { Path = fields[fields.Length - 1], Offset = offset, Detail = fields[0] });
                }
                ShowRows(parsed, semantic.IsChecked == true ? "Resultados da busca semântica" : "Resultados da busca exata");
                if (!string.IsNullOrWhiteSpace(hitList.Error))
                    status.Text = parsed.Count + " resultado(s). " + hitList.Error.Trim();
            });
        }

        private async Task ShowPreview(Row row)
        {
            preview.Clear();
            previewTitle.Text = row.Path;
            if (row.Directory) {
                status.Text = "Pasta selecionada.";
                return;
            }
            await Operate("Carregando a prévia…", async () => {
                preview.Text = await engine.Read(WithCache("preview", archive, row.Path,
                    row.Offset.ToString(CultureInfo.InvariantCulture), "16384"));
                status.Text = "Prévia de texto a partir do byte " + row.Offset + " (até 16 KiB).";
            });
        }

        private Row SelectedRow()
        {
            return (tree.Visibility == Visibility.Visible ? tree.SelectedItem : rows.SelectedItem) as Row;
        }

        private async Task SelectRow(Row row)
        {
            SetActionState();
            if (!busy && row != null)
                await ShowPreview(row);
        }

        private void ShowEntries()
        {
            var roots = new List<Row>();
            var parents = new Dictionary<string, Row>(StringComparer.Ordinal);
            foreach (Row row in entries) {
                row.Children.Clear();
                int slash = row.Path.LastIndexOf('/');
                if (slash < 0)
                    roots.Add(row);
                else
                    parents[row.Path.Substring(0, slash)].Children.Add(row);
                if (row.Directory)
                    parents.Add(row.Path, row);
            }
            rows.Visibility = Visibility.Collapsed;
            rows.ItemsSource = null;
            tree.Visibility = Visibility.Visible;
            tree.ItemsSource = roots;
            rowsTitle.Text = "Entradas";
            previewTitle.Text = "Prévia";
            preview.Clear();
            status.Text = entries.Count + " item(ns).";
            SetActionState();
        }
        private void ShowRows(List<Row> data, string title)
        {
            tree.Visibility = Visibility.Collapsed;
            rows.Visibility = Visibility.Visible;
            rows.ItemsSource = data;
            SetActionState();
            rowsTitle.Text = title;
            previewTitle.Text = "Prévia";
            preview.Clear();
            status.Text = data.Count + " item(ns).";
        }

        private async Task<bool> Operate(string message, Func<Task> action)
        {
            if (busy)
                return false;
            SetBusy(true);
            status.Text = message;
            try { await action(); return true; }
            catch (OperationCanceledException) { status.Text = "Operação cancelada."; }
            catch (IOException error) { status.Text = error.Message; }
            catch (System.ComponentModel.Win32Exception error) {
                status.Text = "Não foi possível iniciar o motor HOLO. " + error.Message;
            }
            finally {
                writes = false;
                SetBusy(false);
                if (closeRequested) window.Close();
            }
            return false;
        }

        private void SetBusy(bool value)
        {
            busy = value;
            Control<ProgressBar>("Progress").Visibility = value ? Visibility.Visible : Visibility.Collapsed;
            open.IsEnabled = rows.IsEnabled = tree.IsEnabled = !value;
            query.IsEnabled = search.IsEnabled = restoreList.IsEnabled = !value && archive != null;
            SetActionState();
        }

        private static string[] Lines(string text)
        {
            return text.Split(new[] { "\r\n", "\n" }, StringSplitOptions.RemoveEmptyEntries);
        }

        private async Task SmokeWorkflow(string root)
        {
            string input = Path.Combine(root, "Entrada");
            Directory.CreateDirectory(Path.Combine(input, "Equipe"));
            string text = "Reunião de projeto e calendário";
            File.WriteAllText(Path.Combine(input, "Equipe", "notas.txt"), text);
            string archivePath = Path.Combine(root, "novo.holo");
            await PackArchive(input, archivePath, false, null);
            if (entries == null || entries.Count != 2 || tree.Items.Count != 1)
                throw new IOException("Falha ao criar e listar: " + status.Text);
            query.Text = "projeto";
            await Search();
            if (rows.Items.Count != 1)
                throw new IOException("Falha na busca exata: " + status.Text);
            var row = (Row)rows.Items[0];
            await ShowPreview(row);
            if (!preview.Text.StartsWith(query.Text, StringComparison.Ordinal))
                throw new IOException("Falha na prévia: " + status.Text);

            string exported = Path.Combine(root, "exportado.txt");
            if (!await ExtractEntry(row, exported) || File.ReadAllText(exported) != text)
                throw new IOException("Falha na extração: " + status.Text);

            string indexed = Path.Combine(root, "indexado.holo");
            if (!await MakeCopy("index", indexed))
                throw new IOException("Falha na indexação: " + status.Text);
            await OpenArchive(indexed);
            semantic.IsChecked = true;
            query.Text = "meeting schedule";
            await Search();
            if (rows.Items.Count != 1 || ((Row)rows.Items[0]).Path != "Equipe/notas.txt")
                throw new IOException("Falha na busca semântica: " + status.Text);

            byte[] damaged = File.ReadAllBytes(archivePath);
            damaged[10] ^= 0xff;
            string damagedPath = Path.Combine(root, "danificado.holo");
            File.WriteAllBytes(damagedPath, damaged);
            await OpenArchive(damagedPath);
            if (!await VerifyArchive() || !preview.Text.Contains("archive\tRecovered"))
                throw new IOException("Falha no diagnóstico: " + status.Text);
            string healed = Path.Combine(root, "reparado.holo");
            if (!await MakeCopy("heal", healed))
                throw new IOException("Falha no reparo: " + status.Text);
            await OpenArchive(healed);
            if (!await VerifyArchive() || !preview.Text.Contains("archive\tIntact"))
                throw new IOException("O arquivo reparado falhou na verificação: " + status.Text);

            string cancelledPath = Path.Combine(root, "cancelado.holo");
            string large = Path.Combine(input, "cancel.bin");
            byte[] data = new byte[12 * 1024 * 1024];
            new Random(7).NextBytes(data);
            File.WriteAllBytes(large, data);
            var pending = WriteOutput(cancelledPath, staging => new[] { "pack", input, staging });
            var timer = System.Diagnostics.Stopwatch.StartNew();
            await window.Dispatcher.InvokeAsync(() => engine.Cancel(), System.Windows.Threading.DispatcherPriority.Input);
            if (timer.Elapsed > TimeSpan.FromSeconds(2))
                throw new IOException("A interface demorou a atender ao cancelamento.");
            try {
                await pending;
                throw new IOException("Cancelamento sem confirmação.");
            } catch (OperationCanceledException) { }
            if (File.Exists(cancelledPath) || Directory.GetDirectories(root, ".holo-studio-*").Length != 0)
                throw new IOException("A operação cancelada deixou saída temporária.");
        }

        [STAThread]
        public static int Main(string[] args)
        {
            var application = new Application();
            Assembly assembly = Assembly.GetExecutingAssembly();
            Window main;
            using (Stream xaml = assembly.GetManifestResourceStream("MainWindow.xaml"))
                main = (Window)XamlReader.Load(xaml);
            var logo = new BitmapImage();
            using (Stream stream = assembly.GetManifestResourceStream("Logo.png")) {
                logo.BeginInit();
                logo.CacheOption = BitmapCacheOption.OnLoad;
                logo.StreamSource = stream;
                logo.EndInit();
            }
            ((Image)main.FindName("Logo")).Source = logo;

            string executable = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "holo.exe");
            using (var motor = new Engine(executable)) {
                var studio = new Studio(main, motor);
                if (args.Length == 3 && args[0] == "--smoke") {
                    main.ShowInTaskbar = false;
                    main.WindowStyle = WindowStyle.None;
                    main.Visibility = Visibility.Hidden;
                    main.Loaded += async (sender, eventArgs) => {
                        try {
                            await studio.OpenArchive(Path.GetFullPath(args[1]));
                            studio.query.Text = args[2];
                            await studio.Search();
                            var row = studio.rows.Items.Count == 0 ? null : studio.rows.Items[0] as Row;
                            if (row == null)
                                throw new IOException(studio.status.Text);
                            await studio.ShowPreview(row);
                            application.Shutdown(studio.preview.Text.StartsWith(args[2], StringComparison.Ordinal) ? 0 : 1);
                        } catch (Exception) { application.Shutdown(1); }
                    };
                } else if (args.Length == 2 && args[0] == "--smoke-workflow") {
                    main.ShowInTaskbar = false;
                    main.WindowStyle = WindowStyle.None;
                    main.Visibility = Visibility.Hidden;
                    main.Loaded += async (sender, eventArgs) => {
                        try {
                            await studio.SmokeWorkflow(Path.GetFullPath(args[1]));
                            application.Shutdown(0);
                        } catch (Exception error) {
                            File.WriteAllText(Path.Combine(args[1], "smoke-error.txt"), error.ToString());
                            application.Shutdown(1);
                        }
                    };                } else if (args.Length == 1) {
                    main.Loaded += async (sender, eventArgs) => await studio.OpenArchive(Path.GetFullPath(args[0]));
                } else if (args.Length == 2 && (args[0] == "--explorer-pack" || args[0] == "--explorer-extract")) {
                    main.Loaded += async (sender, eventArgs) => {
                        var packed = args[0] == "--explorer-pack";
                        bool done = await studio.RunExplorerAction(args[1], packed);
                        if (done && !studio.closeRequested)
                            application.Shutdown(0);
                    };
                }
                return application.Run(main);
            }
        }
    }
}
