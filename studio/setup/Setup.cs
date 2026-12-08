using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using Shapes = System.Windows.Shapes;

namespace HoloStudio
{
    /// <summary>
    /// HOLO-Studio-Setup.exe. Without arguments it shows the install wizard; --uninstall removes the Studio.
    /// --quiet runs without windows (exit 0 on success, 1 on failure, details in %TEMP%\HOLO-Studio-Setup.log),
    /// and --no-associate or --no-explorer-menu leave those registrations out.
    /// </summary>
    internal static class SetupProgram
    {
        [STAThread]
        public static int Main(string[] args)
        {
            bool uninstall = Has(args, "--uninstall"), quiet = Has(args, "--quiet");
            string self = Process.GetCurrentProcess().MainModule.FileName;
            int parent = 0;
            for (int i = 0; i + 1 < args.Length; i++)
                if (args[i] == "--wait-for")
                    int.TryParse(args[i + 1], out parent);
            // The installed copy cannot delete itself, so the uninstaller runs from a temporary copy.
            if (uninstall && parent == 0 && Inside(self, Installer.Root)) {
                string copy = Path.Combine(Path.GetTempPath(), "HoloStudioSetup-" + Guid.NewGuid().ToString("N") + ".exe");
                File.Copy(self, copy);
                Process.Start(copy, string.Join(" ", args) + " --wait-for " + Process.GetCurrentProcess().Id);
                return 0;
            }
            if (parent != 0)
                try { Process.GetProcessById(parent).WaitForExit(15000); } catch (ArgumentException) { }

            int code;
            if (quiet) {
                code = RunQuiet(uninstall, !Has(args, "--no-associate"), !Has(args, "--no-explorer-menu"));
            } else {
                var application = new Application();
                Theme.Load(application);
                Theme.Apply(ThemeMode.System);
                var wizard = new SetupWizard(uninstall);
                string capture = Environment.GetEnvironmentVariable("HOLO_STUDIO_CAPTURE");
                if (!string.IsNullOrEmpty(capture))
                    WindowCapture.SaveFirst(wizard.Window, capture);
                application.Run(wizard.Window);
                code = wizard.ExitCode;
            }
            if (parent != 0)
                Process.Start(new ProcessStartInfo("cmd.exe", "/c ping 127.0.0.1 -n 3 > nul & del \"" + self + "\"") {
                    CreateNoWindow = true, UseShellExecute = false
                });
            return code;
        }

        private static bool Has(string[] args, string flag)
        {
            return Array.IndexOf(args, flag) >= 0;
        }

        private static bool Inside(string path, string folder)
        {
            return Path.GetFullPath(path).StartsWith(Path.GetFullPath(folder).TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase);
        }

        private static int RunQuiet(bool uninstall, bool associate, bool explorerMenu)
        {
            string log = Path.Combine(Path.GetTempPath(), "HOLO-Studio-Setup.log");
            try {
                if (uninstall) Installer.Uninstall(step => { });
                else Installer.Install(associate, explorerMenu, step => { });
                return 0;
            } catch (Exception error) {
                File.AppendAllText(log, DateTime.Now.ToString("s") + " " + error + Environment.NewLine, Encoding.UTF8);
                return 1;
            }
        }
    }

    internal sealed class SetupWizard
    {
        internal readonly Window Window;
        internal int ExitCode = 2;
        private readonly bool uninstall;
        private bool busy, succeeded;

        internal SetupWizard(bool uninstall)
        {
            this.uninstall = uninstall;
            Window = Theme.LoadWindow("SetupWindow.xaml");
            string installed = Installer.Installed ? Installer.InstalledVersion : null;
            if (uninstall) {
                Window.Title = L.T("Desinstalar o HOLO Studio");
                Text("Heading").Text = L.T("Desinstalar o HOLO Studio");
                Text("Subheading").Text = L.F("Versão {0}", installed ?? Installer.Version);
                Text("Intro").Text = L.T("Remove o HOLO Studio, os comandos do Explorador e a associação de arquivos. Suas preferências, dicionários e arquivos .holo continuam no computador.");
                Find<StackPanel>("InstallOptions").Visibility = Visibility.Collapsed;
                Find<Button>("Proceed").Content = "_Desinstalar";
            } else {
                bool upgrade = installed != null;
                Window.Title = upgrade ? L.T("Atualizar o HOLO Studio") : L.T("Instalar o HOLO Studio");
                Text("Heading").Text = Window.Title;
                Text("Subheading").Text = upgrade ? L.F("Versão {0} · instalada: {1}", Installer.Version, installed) : L.F("Versão {0}", Installer.Version);
                Text("Intro").Text = L.T("Compacte, explore e recupere arquivos .holo no seu computador, sem conexão. A instalação vale para o seu usuário e não pede permissão de administrador.");
                Find<TextBox>("Destination").Text = Installer.Root;
                Find<Button>("Proceed").Content = upgrade ? "_Atualizar" : "_Instalar";
            }
            Find<Button>("ShowLicense").Click += (sender, args) => {
                var license = Find<TextBox>("License");
                if (license.Text.Length == 0)
                    using (Stream stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("payload/LICENSE"))
                    using (var reader = new StreamReader(stream, Encoding.UTF8))
                        license.Text = reader.ReadToEnd();
                license.Visibility = license.Visibility == Visibility.Visible ? Visibility.Collapsed : Visibility.Visible;
            };
            Find<Button>("Proceed").Click += async (sender, args) => await Run();
            Find<Button>("Finish").Click += (sender, args) => {
                if (succeeded && !uninstall && Find<CheckBox>("Launch").IsChecked == true)
                    Process.Start(Path.Combine(Installer.Root, "HoloStudio.exe"));
                Window.Close();
            };
            Window.Closing += (sender, args) => args.Cancel = busy;
        }

        private T Find<T>(string name) where T : class
        {
            return (T)Window.FindName(name);
        }

        private TextBlock Text(string name)
        {
            return Find<TextBlock>(name);
        }

        private async Task Run()
        {
            bool associate = Find<CheckBox>("Associate").IsChecked == true;
            bool explorerMenu = Find<CheckBox>("ExplorerMenu").IsChecked == true;
            Find<StackPanel>("OptionsPage").Visibility = Visibility.Collapsed;
            Find<StackPanel>("ProgressPage").Visibility = Visibility.Visible;
            TextBlock step = Text("Step");
            step.Text = uninstall ? L.T("Desinstalando…") : L.T("Instalando…");
            Action<string> report = message => Window.Dispatcher.BeginInvoke(new Action(() => step.Text = message));
            busy = true;
            Exception failure = null;
            try {
                await Task.Run(() => {
                    if (uninstall) Installer.Uninstall(report);
                    else Installer.Install(associate, explorerMenu, report);
                });
            } catch (Exception error) {
                failure = error;
            }
            busy = false;
            succeeded = failure == null;
            ExitCode = succeeded ? 0 : 1;
            Find<StackPanel>("ProgressPage").Visibility = Visibility.Collapsed;
            Find<StackPanel>("DonePage").Visibility = Visibility.Visible;
            var launch = Find<CheckBox>("Launch");
            launch.Visibility = succeeded && !uninstall ? Visibility.Visible : Visibility.Collapsed;
            if (succeeded) {
                Text("ResultHeading").Text = uninstall ? L.T("O HOLO Studio foi removido") : L.T("O HOLO Studio está instalado");
                Text("ResultText").Text = uninstall
                    ? L.T("Suas preferências, dicionários e arquivos .holo continuam no computador.")
                    : L.T("Abra pelo menu Iniciar ou com um clique duplo num arquivo .holo. No Windows 11, os comandos do Explorador ficam em Mostrar mais opções.");
            } else {
                Text("ResultHeading").Text = uninstall ? L.T("Não foi possível desinstalar") : L.T("Não foi possível instalar");
                Text("ResultText").Text = failure.Message;
                Find<Button>("Finish").Content = L.T("Fechar");
                Find<Shapes.Path>("ResultMark").Data = (Geometry)Theme.Resource("G.Cross");
                foreach (string name in new[] { "ResultShape", "ResultMark" })
                    Find<Shapes.Path>(name).SetResourceReference(Shapes.Shape.StrokeProperty, "B.Danger");
                Find<Border>("ResultTile").SetResourceReference(Border.BackgroundProperty, "B.DangerSoft");
            }
            Find<Button>("Finish").Focus();
        }
    }
}
