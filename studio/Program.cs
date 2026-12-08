using System;
using System.IO;
using System.Reflection;
using System.Text;
using System.Windows;
using System.Windows.Threading;

namespace HoloStudio
{
    internal static class Program
    {
        internal static string Version
        {
            get {
                var attribute = Assembly.GetExecutingAssembly().GetCustomAttribute<AssemblyInformationalVersionAttribute>();
                return attribute == null ? "dev" : attribute.InformationalVersion;
            }
        }

        [STAThread]
        public static int Main(string[] args)
        {
            // Before any window: a process whose selection item went to another one ends here.
            System.Collections.Generic.List<string> selection = null;
            if (args.Length >= 3 && Explorer.IsPack(args[0]) && args[1] == "--selection") {
                selection = new System.Collections.Generic.List<string>();
                for (int i = 2; i < args.Length; i++)
                    selection.Add(Path.GetFullPath(args[i]));
                args = new[] { args[0], selection[0] };
            } else if (args.Length >= 2 && Explorer.IsPack(args[0])) {
                selection = Selection.Gather(Path.GetFullPath(args[1]), args[0]);
                if (selection == null)
                    return 0;
            }
            var application = new Application();
            application.DispatcherUnhandledException += (sender, e) => Report(e);
            Theme.Load(application);
            bool automation = args.Length > 0 && (args[0] == "--smoke" || args[0] == "--smoke-workflow"
                || args[0] == "--screenshot");
            // Checks and documentation captures keep the Portuguese source text unless HOLO_LANG asks otherwise.
            if (automation && string.IsNullOrEmpty(Environment.GetEnvironmentVariable("HOLO_LANG")))
                L.UseSource();
            else if (!automation)
                ExplorerLabels.Refresh(false);
            Settings settings = automation ? new Settings { Persist = false } : Settings.Load();
            Theme.Apply(settings.ThemeChoice);
            string capture = Environment.GetEnvironmentVariable("HOLO_STUDIO_CAPTURE");
            if (!string.IsNullOrEmpty(capture))
                Smoke.CaptureNextWindow(capture);

            string executable = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "holo.exe");
            using (var engine = new Engine(executable)) {
                if (args.Length >= 2 && Explorer.Handles(args[0]))
                    return Explorer.Run(application, engine, args, selection);
                if (args.Length >= 2 && args[0] == "--screenshot")
                    return Smoke.Screenshot(application, engine, args);
                if (args.Length == 1 && settings.MountOnOpen && MountSession.WinFspInstalled
                    && File.Exists(args[0]) && string.Equals(Path.GetExtension(args[0]), ".holo", StringComparison.OrdinalIgnoreCase))
                    return Explorer.Run(application, engine, new[] { Explorer.Mount, args[0] }, null);
                var studio = new Studio(engine, settings);
                if (args.Length == 2 && args[0] == "--smoke-workflow")
                    return Smoke.RunWorkflow(application, studio, args[1]);
                if (args.Length == 3 && args[0] == "--smoke")
                    return Smoke.RunSearch(application, studio, args[1], args[2]);
                if (args.Length == 2 && args[0] == "--compress") {
                    string source = Path.GetFullPath(args[1]);
                    studio.Window.Loaded += async (sender, e) => await studio.Compress(source);
                } else if (args.Length == 3 && args[0] == "--snapshot-drop") {
                    string archive = Path.GetFullPath(args[1]), folder = Path.GetFullPath(args[2]);
                    studio.Window.Loaded += async (sender, e) => {
                        if (await studio.OpenArchive(archive))
                            await studio.OfferSnapshot(folder, true);
                    };
                } else if (args.Length == 2 && args[0] == "--snapshot-add") {
                    string target = Path.GetFullPath(args[1]);
                    studio.Window.Loaded += async (sender, e) => {
                        if (await studio.OpenArchive(target))
                            await studio.PickSnapshotFolder();
                    };
                } else if (args.Length == 2 && args[0] == "--open") {
                    string target = Path.GetFullPath(args[1]);
                    studio.Window.Loaded += async (sender, e) => await studio.OpenArchive(target);
                } else if (args.Length == 1) {
                    string target = Path.GetFullPath(args[0]);
                    studio.Window.Loaded += async (sender, e) => {
                        if (File.Exists(target) && (string.Equals(Path.GetExtension(target), ".holo", StringComparison.OrdinalIgnoreCase)
                            || ExternalArchive.Is(target)))
                            await studio.OpenArchive(target);
                        else if (Files.Exists(target))
                            await studio.Compress(target);
                    };
                }
                return application.Run(studio.Window);
            }
        }

        private static void Report(DispatcherUnhandledExceptionEventArgs e)
        {
            try {
                Directory.CreateDirectory(Paths.Data);
                File.AppendAllText(Path.Combine(Paths.Data, "studio-errors.log"),
                    DateTime.Now.ToString("s") + " " + e.Exception + Environment.NewLine, Encoding.UTF8);
            } catch (IOException) { } catch (UnauthorizedAccessException) { }
            Window owner = Application.Current == null ? null : Application.Current.MainWindow;
            if (owner != null && owner.IsVisible) {
                e.Handled = true;
                Prompt.Show(owner, PromptKind.Error, L.T("Erro inesperado no HOLO Studio"),
                    L.F("A operação foi interrompida. Os detalhes foram gravados em {0}.", Path.Combine(Paths.Data, "studio-errors.log")),
                    e.Exception.Message, "OK");
            }
        }
    }
}
