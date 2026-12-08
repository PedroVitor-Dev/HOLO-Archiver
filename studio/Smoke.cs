using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.IO.Packaging;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace HoloStudio
{
    /// <summary>Hooks used by the automated workflow and by the documentation screenshots.</summary>
    internal sealed partial class Studio
    {
        internal Engine Engine { get { return engine; } }
        internal List<Item> Hits { get { return hits; } }
        internal int RowCount { get { return rows.Items.Count; } }

        internal void SetQuery(string text, bool concepts)
        {
            query.Text = text;
            semantic.IsChecked = concepts;
        }

        internal void Select(Item item)
        {
            rows.SelectedItem = item;
            rows.ScrollIntoView(item);
        }

        internal Item Row(string path)
        {
            return rows.Items.Cast<Item>().FirstOrDefault(item => item.Path == path && !item.IsParent);
        }
    }

    internal static class Smoke
    {
        private static void Hide(Window window)
        {
            window.ShowInTaskbar = false;
            window.ShowActivated = false;
            window.WindowStartupLocation = WindowStartupLocation.Manual;
            window.Left = -20000;
            window.Top = -20000;
        }

        internal static int RunSearch(Application application, Studio studio, string archive, string phrase)
        {
            Hide(studio.Window);
            studio.Unattended = true;
            studio.Window.Loaded += async (sender, args) => {
                try {
                    if (!await studio.OpenArchive(Path.GetFullPath(archive)))
                        throw new IOException(studio.StatusText);
                    studio.SetQuery(phrase, false);
                    if (!await studio.Search() || studio.Hits.Count == 0)
                        throw new IOException(studio.StatusText);
                    Item hit = studio.Hits[0];
                    studio.Select(hit);
                    await studio.LoadPreview(hit);
                    application.Shutdown(studio.PreviewText.StartsWith(phrase, StringComparison.Ordinal) ? 0 : 1);
                } catch (Exception) { application.Shutdown(1); }
            };
            return application.Run(studio.Window);
        }

        internal static int RunWorkflow(Application application, Studio studio, string root)
        {
            Hide(studio.Window);
            studio.Unattended = true;
            studio.Window.Loaded += async (sender, args) => {
                try {
                    await Workflow(studio, Path.GetFullPath(root));
                    application.Shutdown(0);
                } catch (Exception error) {
                    File.WriteAllText(Path.Combine(root, "smoke-error.txt"), error.ToString());
                    application.Shutdown(1);
                }
            };
            return application.Run(studio.Window);
        }

        private static Exception Failure(Studio studio, string step)
        {
            return new IOException("Falha em " + step + ": " + studio.StatusText);
        }

        private static async Task Workflow(Studio studio, string root)
        {
            string input = Path.Combine(root, "Entrada");
            Directory.CreateDirectory(Path.Combine(input, "Equipe"));
            string text = "Reunião de projeto e calendário";
            File.WriteAllText(Path.Combine(input, "Equipe", "notas.txt"), text);
            File.WriteAllText(Path.Combine(input, "leia-me.txt"), "HOLO Studio");
            string archivePath = Path.Combine(root, "novo.holo");
            if (!await studio.PackArchive(new CompressRequest { Source = input, Target = archivePath, Structured = false }))
                throw Failure(studio, "criar");
            ArchiveIndex archive = studio.Archive;
            if (archive == null || archive.FileCount != 2 || archive.FolderCount != 1 || studio.RowCount != 2
                || archive.Format != "0.7" || archive.Protection != "normal" || !archive.FolderSource)
                throw Failure(studio, "listar");
            Item notes = archive.Entries["Equipe/notas.txt"];
            if (notes.Stored == 0 || notes.Hash == null || notes.Hash.Length != 64 || string.IsNullOrEmpty(notes.TypeName)
                || archive.Entries["Equipe"].Files != 1 || archive.Entries["Equipe"].Size != notes.Size)
                throw Failure(studio, "detalhar as entradas");
            studio.Navigate("Equipe", null);
            if (studio.RowCount != 2 || studio.Row("Equipe/notas.txt") == null)
                throw Failure(studio, "navegar");
            studio.GoUp();
            if (studio.RowCount != 2 || studio.Row("Equipe") == null)
                throw Failure(studio, "subir de nível");

            studio.SetQuery("projeto", false);
            if (!await studio.Search() || studio.Hits.Count != 1)
                throw Failure(studio, "buscar");
            Item hit = studio.Hits[0];
            studio.Select(hit);
            if (!await studio.LoadPreview(hit) || !studio.PreviewText.StartsWith("projeto", StringComparison.Ordinal))
                throw Failure(studio, "carregar a prévia");

            string exported = Path.Combine(root, "exportado.txt");
            if (!await studio.ExtractEntry(notes, exported) || File.ReadAllText(exported) != text)
                throw Failure(studio, "extrair uma entrada");
            studio.Navigate("", null);
            string whole = Path.Combine(root, "Extraido");
            if (!await studio.ExtractTo(whole, null, false, null)
                || File.ReadAllText(Path.Combine(whole, "Equipe", "notas.txt")) != text)
                throw Failure(studio, "extrair o arquivo");
            if (await studio.ExtractTo(whole, new List<Item> { archive.Entries["Equipe"] }, false, false))
                throw Failure(studio, "recusar o conflito");
            if (!await studio.ExtractTo(whole, new List<Item> { archive.Entries["Equipe"] }, false, true)
                || File.ReadAllText(Path.Combine(whole, "Equipe (2)", "notas.txt")) != text
                || File.ReadAllText(Path.Combine(whole, "Equipe", "notas.txt")) != text)
                throw Failure(studio, "manter os dois");

            if (MountSession.WinFspInstalled) {
                await studio.ToggleMount();
                string drive = studio.MountedDrive;
                if (drive == null || File.ReadAllText(Path.Combine(drive + "\\", "Equipe", "notas.txt")) != text)
                    throw Failure(studio, "montar como unidade");
                studio.Unmount(true);
                if (studio.MountedDrive != null || Directory.Exists(drive + "\\"))
                    throw Failure(studio, "desmontar");
            }

            // A copy is extracted while it is deleted, then the original opens again for the next steps.
            string consumable = Path.Combine(root, "consumivel.holo");
            File.Copy(archivePath, consumable);
            string freed = Path.Combine(root, "Liberado");
            if (!await studio.OpenArchive(consumable) || !await studio.ExtractFreeingSpace(freed, true)
                || File.ReadAllText(Path.Combine(freed, "Equipe", "notas.txt")) != text || File.Exists(consumable)
                || Consume.Pending(consumable) || studio.Archive != null)
                throw Failure(studio, "extrair liberando espaço");
            if (!await studio.OpenArchive(archivePath))
                throw Failure(studio, "reabrir depois de liberar espaço");

            string indexed = Path.Combine(root, "indexado.holo");
            if (!await studio.MakeCopy("index", indexed) || !await studio.OpenArchive(indexed))
                throw Failure(studio, "indexar");
            studio.SetQuery("meeting schedule", true);
            if (!await studio.Search() || studio.Hits.Count != 1 || studio.Hits[0].Path != "Equipe/notas.txt"
                || !studio.Hits[0].Semantic)
                throw Failure(studio, "buscar por conceitos");

            byte[] damaged = File.ReadAllBytes(archivePath);
            damaged[10] ^= 0xff;
            string damagedPath = Path.Combine(root, "danificado.holo");
            File.WriteAllBytes(damagedPath, damaged);
            if (!await studio.OpenArchive(damagedPath) || !await studio.Verify()
                || !studio.ReportText.Contains("archive\tRecovered"))
                throw Failure(studio, "diagnosticar");
            string healed = Path.Combine(root, "reparado.holo");
            if (!await studio.MakeCopy("heal", healed) || !await studio.OpenArchive(healed) || !await studio.Verify()
                || !studio.ReportText.Contains("archive\tIntact"))
                throw Failure(studio, "reparar");
            if (!await studio.OpenArchive(damagedPath))
                throw Failure(studio, "reabrir");
            string rescued = Path.Combine(root, "Resgate");
            if (!await studio.SalvageTo(rescued) || File.ReadAllText(Path.Combine(rescued, "Equipe", "notas.txt")) != text)
                throw Failure(studio, "resgatar");

            string timeline = Path.Combine(root, "Historico.holo");
            File.Copy(archivePath, timeline);
            if (!await studio.OpenArchive(timeline))
                throw Failure(studio, "abrir o histórico");
            File.WriteAllText(Path.Combine(input, "leia-me.txt"), "Nova versão");
            if (!await studio.AddSnapshot(input) || studio.Archive.SnapshotCount != 2)
                throw Failure(studio, "adicionar snapshot");
            List<SnapshotItem> history = await studio.ReadSnapshots();
            if (history == null || history.Count != 2 || history[0].Id != 2 || history[1].Id != 1)
                throw Failure(studio, "listar snapshots");
            bool shown = false;
            Action<string, Window> inspect = (resource, dialog) => {
                if (resource != "SnapshotsDialog.xaml")
                    return;
                dialog.ContentRendered += (sender, args) => {
                    var list = Prompt.Find<System.Windows.Controls.ListView>(dialog, "Snapshots");
                    shown = list.Items.Count == 2 && ((SnapshotItem)list.Items[0]).Id == 2;
                    dialog.Close();
                };
            };
            Theme.WindowCreated += inspect;
            try { await studio.ShowSnapshots(); }
            finally { Theme.WindowCreated -= inspect; }
            if (!shown)
                throw Failure(studio, "mostrar a linha do tempo");
            string restored = Path.Combine(root, "Snapshot original");
            if (!await studio.RestoreSnapshot(1, restored)
                || File.ReadAllText(Path.Combine(restored, "leia-me.txt")) != "HOLO Studio")
                throw Failure(studio, "restaurar snapshot");
            File.WriteAllText(Path.Combine(input, "leia-me.txt"), "HOLO Studio");

            string media = Path.Combine(root, "Midia");
            Directory.CreateDirectory(media);
            var pixels = BitmapSource.Create(4, 4, 96, 96, PixelFormats.Bgr24, null, new byte[4 * 4 * 3], 12);
            var png = new PngBitmapEncoder();
            png.Frames.Add(BitmapFrame.Create(pixels));
            using (FileStream stream = File.Create(Path.Combine(media, "foto.png")))
                png.Save(stream);
            byte[] noise = new byte[64 * 1024];
            new Random(3).NextBytes(noise);
            File.WriteAllBytes(Path.Combine(media, "dados.bin"), noise);
            string mediaArchive = Path.Combine(root, "midia.holo");
            if (!await studio.PackArchive(new CompressRequest { Source = media, Target = mediaArchive, Structured = false }))
                throw Failure(studio, "criar o arquivo de mídia");
            Item photo = studio.Row("foto.png");
            studio.Select(photo);
            if (!await studio.LoadPreview(photo) || !studio.ShowingImage)
                throw Failure(studio, "mostrar a imagem");
            Item binary = studio.Row("dados.bin");
            studio.Select(binary);
            if (!await studio.LoadPreview(binary) || studio.PreviewNote == null)
                throw Failure(studio, "reconhecer o binário");

            // The same files in a ZIP, read by the compatibility engine.
            string zip = Path.Combine(root, "midia.zip");
            using (Package package = Package.Open(zip, FileMode.CreateNew)) {
                foreach (string name in new[] { "foto.png", "dados.bin" }) {
                    PackagePart part = package.CreatePart(new Uri("/" + name, UriKind.Relative), "application/octet-stream",
                        CompressionOption.Normal);
                    using (Stream target = part.GetStream())
                    using (FileStream source = File.OpenRead(Path.Combine(media, name)))
                        source.CopyTo(target);
                }
                PackagePart note = package.CreatePart(new Uri("/leia-me.txt", UriKind.Relative), "text/plain", CompressionOption.Normal);
                using (var writer = new StreamWriter(note.GetStream()))
                    writer.Write("HOLO Studio dentro de um ZIP");
            }
            if (!await studio.OpenArchive(zip))
                throw Failure(studio, "abrir o ZIP");
            Item zipped = studio.Row("foto.png");
            if (zipped == null || zipped.Hash != null)
                throw Failure(studio, "listar o ZIP");
            studio.Select(zipped);
            if (!await studio.LoadPreview(zipped) || !studio.ShowingImage)
                throw Failure(studio, "mostrar a imagem de dentro do ZIP");
            Item zippedText = studio.Row("leia-me.txt");
            studio.Select(zippedText);
            if (!await studio.LoadPreview(zippedText) || studio.PreviewText != "HOLO Studio dentro de um ZIP")
                throw Failure(studio, "mostrar o texto de dentro do ZIP");
            Item zippedBinary = studio.Row("dados.bin");
            studio.Select(zippedBinary);
            if (!await studio.LoadPreview(zippedBinary) || studio.PreviewNote == null)
                throw Failure(studio, "reconhecer o binário de dentro do ZIP");

            Theme.Apply(ThemeMode.Dark);
            if (!Theme.Dark || ((SolidColorBrush)Theme.Brush("B.Window")).Color.R > 64)
                throw new IOException("Falha ao aplicar o tema escuro.");
            Theme.Apply(ThemeMode.Light);
            if (Theme.Dark || ((SolidColorBrush)Theme.Brush("B.Window")).Color.R < 192)
                throw new IOException("Falha ao aplicar o tema claro.");

            string cancelledPath = Path.Combine(root, "cancelado.holo");
            string large = Path.Combine(input, "cancel.bin");
            byte[] data = new byte[12 * 1024 * 1024];
            new Random(7).NextBytes(data);
            File.WriteAllBytes(large, data);
            Task<string> pending = Files.WriteNew(studio.Engine, cancelledPath, staging => new[] { "pack", input, staging }, false);
            var timer = System.Diagnostics.Stopwatch.StartNew();
            await studio.Window.Dispatcher.InvokeAsync(() => studio.Engine.Cancel(), DispatcherPriority.Input);
            if (timer.Elapsed > TimeSpan.FromSeconds(2))
                throw new IOException("A interface demorou a atender ao cancelamento.");
            try {
                await pending;
                throw new IOException("Cancelamento sem confirmação.");
            } catch (OperationCanceledException) { }
            if (File.Exists(cancelledPath) || Directory.GetDirectories(root, Files.StagingPrefix + "*").Length != 0
                || Directory.GetDirectories(whole, Files.StagingPrefix + "*").Length != 0)
                throw new IOException("A operação cancelada deixou saída temporária.");
        }

        // ---------------------------------------------------------------- screenshots

        internal static int Screenshot(Application application, Engine engine, string[] args)
        {
            string output = Path.GetFullPath(args[1]);
            var options = new Dictionary<string, string>();
            for (int i = 2; i < args.Length; i++) {
                string key = args[i];
                string value = i + 1 < args.Length && !args[i + 1].StartsWith("--", StringComparison.Ordinal) ? args[++i] : "";
                options[key] = value;
            }
            string value2;
            Theme.Apply(options.TryGetValue("--theme", out value2) && value2 == "dark" ? ThemeMode.Dark : ThemeMode.Light);
            if (options.TryGetValue("--task-progress", out value2))
                return CaptureTaskProgress(application, output, double.Parse(value2, CultureInfo.InvariantCulture));
            var settings = new Settings { Persist = false };
            var studio = new Studio(engine, settings) { Unattended = !options.ContainsKey("--dialog") };
            Window window = studio.Window;
            double width = 1280, height = 800;
            if (options.TryGetValue("--size", out value2)) {
                string[] parts = value2.Split('x');
                width = double.Parse(parts[0], CultureInfo.InvariantCulture);
                height = double.Parse(parts[1], CultureInfo.InvariantCulture);
            }
            window.Width = width;
            window.Height = height;
            window.ShowInTaskbar = false;
            window.ShowActivated = false;
            window.WindowStartupLocation = WindowStartupLocation.Manual;
            window.Left = -20000;
            window.Top = -20000;
            string dialog;
            if (options.TryGetValue("--dialog", out dialog))
                Theme.WindowCreated += (resource, created) => {
                    if (!resource.StartsWith(dialog, StringComparison.OrdinalIgnoreCase))
                        return;
                    created.ContentRendered += async (sender, e) => {
                        await Task.Delay(500);
                        WindowCapture.Save(created, output);
                        created.Close();
                    };
                };
            window.Loaded += async (sender, e) => {
                try {
                    string archive, folder, select, phrase, source;
                    if (options.TryGetValue("--archive", out archive)) {
                        if (!await studio.OpenArchive(Path.GetFullPath(archive)))
                            throw new IOException(studio.StatusText);
                        if (options.TryGetValue("--folder", out folder))
                            studio.Navigate(folder, null);
                        if (options.ContainsKey("--verify"))
                            await studio.Verify();
                        if (options.TryGetValue("--search", out phrase)) {
                            studio.SetQuery(phrase, options.ContainsKey("--semantic"));
                            await studio.Search();
                        }
                        if (options.TryGetValue("--select", out select)) {
                            Item item = studio.Row(select);
                            if (item == null && studio.Hits != null)
                                item = studio.Hits.FirstOrDefault(hit => hit.Path == select);
                            if (item == null)
                                throw new IOException("Entrada não encontrada para a captura: " + select);
                            studio.Select(item);
                            if (!item.IsDirectory)
                                await studio.LoadPreview(item);
                        }
                    }
                    string share;
                    if (options.TryGetValue("--progress", out share))
                        await studio.ShowProgressSample(double.Parse(share, CultureInfo.InvariantCulture));
                    if (options.TryGetValue("--compress", out source))
                        await studio.Compress(Path.GetFullPath(source));
                    else if (dialog == "ExtractDialog")
                        await studio.OpenExtractDialog();
                    else if (dialog == "PromptDialog" && options.TryGetValue("--conflict", out source))
                        await studio.ExtractTo(Path.GetFullPath(source), null, false, null);
                    else if (dialog == "PromptDialog" && options.ContainsKey("--update"))
                        await studio.OfferUpdateSample();
                    else if (dialog == "PromptDialog")
                        await studio.OpenAbout();
                    string menu;
                    if (options.TryGetValue("--menu", out menu)) {
                        await Task.Delay(300);
                        CaptureMenu(studio, int.Parse(menu, CultureInfo.InvariantCulture), output);
                    } else if (dialog == null) {
                        await Task.Delay(600);
                        if (options.ContainsKey("--progress"))
                            WindowCapture.SaveContent(window, output);
                        else
                            WindowCapture.Save(window, output);
                    }
                    application.Shutdown(0);
                } catch (Exception error) {
                    File.WriteAllText(output + ".error.txt", error.ToString());
                    application.Shutdown(1);
                }
            };
            return application.Run(window);
        }

        /// <summary>Documentation hook: the Explorer window midway through a sample extraction.</summary>
        private static int CaptureTaskProgress(Application application, string output, double fraction)
        {
            Window window = Theme.LoadWindow("TaskWindow.xaml");
            window.Title = "Extrair com HOLO";
            Prompt.Find<System.Windows.Controls.TextBlock>(window, "Heading").Text = "Extraindo “Projeto Aurora.holo”";
            Prompt.Find<System.Windows.Controls.TextBlock>(window, "Detail").Text = "Para a pasta nova “Projeto Aurora”";
            var meter = new ProgressMeter(Prompt.Find<System.Windows.Controls.ProgressBar>(window, "Progress"),
                Prompt.Find<System.Windows.Controls.TextBlock>(window, "Percent"),
                Prompt.Find<System.Windows.Controls.TextBlock>(window, "Stats"));
            window.ShowInTaskbar = false;
            window.ShowActivated = false;
            window.WindowStartupLocation = WindowStartupLocation.Manual;
            window.Left = -20000;
            window.Top = -20000;
            window.ContentRendered += async (sender, e) => {
                try {
                    meter.Reset("Preparando…");
                    const ulong total = 734003200;
                    for (int step = 1; step <= 6; step++) {
                        double share = fraction * step / 6;
                        meter.Reporter.Report(new EngineProgress {
                            DoneBytes = (ulong)(total * share), TotalBytes = total,
                            DoneFiles = (ulong)(1248 * share), TotalFiles = 1248
                        });
                        await Task.Delay(260);
                    }
                    await Task.Delay(500);
                    if (fraction >= 1)
                        await meter.Complete();
                    WindowCapture.SaveContent(window, output);
                    application.Shutdown(0);
                } catch (Exception error) {
                    File.WriteAllText(output + ".error.txt", error.ToString());
                    application.Shutdown(1);
                }
            };
            return application.Run(window);
        }

        private static void CaptureMenu(Studio studio, int index, string output)
        {
            var menu = (System.Windows.Controls.Menu)studio.Window.FindName("MainMenu");
            var item = (System.Windows.Controls.MenuItem)menu.Items[index];
            item.IsSubmenuOpen = true;
            item.UpdateLayout();
            var popup = (System.Windows.Controls.Primitives.Popup)item.Template.FindName("PART_Popup", item);
            var child = (FrameworkElement)popup.Child;
            child.UpdateLayout();
            var bitmap = new RenderTargetBitmap((int)Math.Ceiling(child.ActualWidth), (int)Math.Ceiling(child.ActualHeight),
                96, 96, PixelFormats.Pbgra32);
            bitmap.Render(child);
            var encoder = new PngBitmapEncoder();
            encoder.Frames.Add(BitmapFrame.Create(bitmap));
            using (FileStream stream = File.Create(output))
                encoder.Save(stream);
            item.IsSubmenuOpen = false;
        }

        /// <summary>Documentation hook: saves the first XAML window that appears, then closes it as cancelled.</summary>
        internal static void CaptureNextWindow(string output)
        {
            bool done = false;
            Theme.WindowCreated += (resource, created) => {
                created.ContentRendered += async (sender, e) => {
                    if (done)
                        return;
                    done = true;
                    await Task.Delay(600);
                    WindowCapture.Save(created, Path.GetFullPath(output));
                    created.Close();
                };
            };
        }
    }
}
