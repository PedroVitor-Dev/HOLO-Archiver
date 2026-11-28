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
        internal ulong Offset;
        internal bool Directory;
    }

    internal sealed class Studio
    {
        private readonly Window window;
        private readonly Engine engine;
        private readonly Button open, restoreList, search, cancel;
        private readonly TextBlock archiveName, rowsTitle, previewTitle, status;
        private readonly TextBox query, preview;
        private readonly ListView rows;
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

            open.Click += async (sender, args) => await PickArchive();
            restoreList.Click += (sender, args) => ShowRows(entries, "Entradas");
            search.Click += async (sender, args) => await Search();
            cancel.Click += (sender, args) => engine.Cancel();
            rows.SelectionChanged += async (sender, args) => {
                var row = rows.SelectedItem as Row;
                if (!busy && row != null)
                    await ShowPreview(row);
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
                } else if (args.Key == Key.Escape && busy) {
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
                    engine.Cancel();
                    status.Text = "Cancelando. Aguarde para fechar a janela.";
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
                if (!protocolChecked) {
                    if ((await engine.Read("studio-protocol")).Trim() != "1")
                        throw new IOException("Versão do motor incompatível com o Studio.");
                    protocolChecked = true;
                }
                string output = await engine.Read("list", path);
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
                ShowRows(entries, "Entradas");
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
                EngineReply hitList = await engine.Run("search", archive, phrase);
                if (hitList.ExitCode != 0)
                    throw new IOException(hitList.Error.Trim());
                var parsed = new List<Row>();
                foreach (string line in Lines(hitList.Output)) {
                    string[] fields = line.Split('\t');
                    ulong offset;
                    if (fields.Length != 2 || !ulong.TryParse(fields[0], NumberStyles.None, CultureInfo.InvariantCulture, out offset))
                        throw new IOException("Resposta de busca inválida.");
                    parsed.Add(new Row { Path = fields[1], Offset = offset, Detail = fields[0] });
                }
                ShowRows(parsed, "Resultados da busca exata");
                if (!string.IsNullOrWhiteSpace(hitList.Error))
                    status.Text = parsed.Count + " resultado(s). A busca atingiu um limite.";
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
                preview.Text = await engine.Read("preview", archive, row.Path,
                    row.Offset.ToString(CultureInfo.InvariantCulture), "16384");
                status.Text = "Prévia de texto a partir do byte " + row.Offset + " (até 16 KiB).";
            });
        }

        private void ShowRows(List<Row> data, string title)
        {
            rows.ItemsSource = data;
            rowsTitle.Text = title;
            previewTitle.Text = "Prévia";
            preview.Clear();
            status.Text = data.Count + " item(ns).";
        }

        private async Task Operate(string message, Func<Task> action)
        {
            if (busy)
                return;
            SetBusy(true);
            status.Text = message;
            try { await action(); }
            catch (OperationCanceledException) { status.Text = "Operação cancelada."; }
            catch (IOException error) { status.Text = error.Message; }
            catch (System.ComponentModel.Win32Exception error) {
                status.Text = "Não foi possível iniciar o motor HOLO. " + error.Message;
            }
            finally { SetBusy(false); }
        }

        private void SetBusy(bool value)
        {
            busy = value;
            open.IsEnabled = rows.IsEnabled = !value;
            query.IsEnabled = search.IsEnabled = restoreList.IsEnabled = !value && archive != null;
            cancel.IsEnabled = value;
        }

        private static string[] Lines(string text)
        {
            return text.Split(new[] { "\r\n", "\n" }, StringSplitOptions.RemoveEmptyEntries);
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
                } else if (args.Length == 1) {
                    main.Loaded += async (sender, eventArgs) => await studio.OpenArchive(Path.GetFullPath(args[0]));
                }
                return application.Run(main);
            }
        }
    }
}
