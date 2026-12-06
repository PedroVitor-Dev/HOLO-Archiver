using Microsoft.Win32;
using System;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Media;

namespace HoloStudio
{
    [DataContract]
    internal sealed class GbaLaunchSettings
    {
        [DataMember(Name = "title")] public string Title { get; set; }
        [DataMember(Name = "subtitle")] public string Subtitle { get; set; }
        [DataMember(Name = "play_label")] public string PlayLabel { get; set; }
        [DataMember(Name = "palette")] public string Palette { get; set; }
        [DataMember(Name = "rom_sha256")] public string RomSha256 { get; set; }
        [DataMember(Name = "rom_size")] public long RomSize { get; set; }
    }

    internal sealed class GbaGame
    {
        private readonly EmbeddedGame package;
        private readonly GbaMenuLook menu = new GbaMenuLook();
        private readonly Window window;
        private string rom;
        private bool working;

        [STAThread]
        private static int Main(string[] args)
        {
            try {
                var application = new Application();
                var game = new GbaGame(new EmbeddedGame(Assembly.GetExecutingAssembly().Location),
                    args.Length == 1 ? args[0] : null);
                return application.Run(game.window);
            }
            catch (Exception error) {
                MessageBox.Show(error.Message, "Menu do jogo", MessageBoxButton.OK, MessageBoxImage.Error);
                return 1;
            }
        }

        private GbaGame(EmbeddedGame package, string initialRom)
        {
            this.package = package;
            var settings = package.Settings;
            menu.Apply(settings.Title, settings.Subtitle, settings.PlayLabel, GbaPalette.Find(settings.Palette));
            window = new Window {
                Title = settings.Title, Width = 590, Height = 410, MinWidth = 520, MinHeight = 365,
                Background = new SolidColorBrush(Color.FromRgb(16, 24, 38)),
                WindowStartupLocation = WindowStartupLocation.CenterScreen,
                UseLayoutRounding = true, AllowDrop = true, Content = menu.Root
            };
            menu.Play.Click += async (sender, e) => await Play();
            menu.ChooseRom.Click += async (sender, e) => await PickRom();
            menu.Exit.Click += (sender, e) => window.Close();
            menu.Controls.Click += (sender, e) => MessageBox.Show(window,
                "Setas   Movimento\nZ / X   A / B\nA / S   L / R\nEnter   Start\nShift direito   Select\nEsc   Menu e configurações",
                "Controles padrão", MessageBoxButton.OK, MessageBoxImage.Information);
            window.Closing += (sender, e) => { e.Cancel = working; };
            window.Loaded += async (sender, e) => {
                if (initialRom != null) {
                    await SelectRom(initialRom);
                } else {
                    SetWorking(true, "Buscando a ROM ao lado do executável…");
                    try { rom = await Task.Run(() => FindNearby()); }
                    finally { SetWorking(false, RomStatus()); }
                }
                menu.Play.Focus();
            };
            window.DragOver += (sender, e) => {
                e.Effects = !working && DroppedRom(e) != null ? DragDropEffects.Copy : DragDropEffects.None;
                e.Handled = true;
            };
            window.Drop += async (sender, e) => {
                e.Handled = true;
                string selected = DroppedRom(e);
                if (!working && selected != null) await SelectRom(selected);
            };
        }

        private static string DroppedRom(DragEventArgs e)
        {
            var files = e.Data.GetData(DataFormats.FileDrop) as string[];
            return files != null && files.Length == 1 && File.Exists(files[0]) ? files[0] : null;
        }

        private string FindNearby()
        {
            try {
                foreach (string path in Directory.EnumerateFiles(Path.GetDirectoryName(package.FileName), "*.gba").Take(64)) {
                    try { using (OpenRom(path)) return path; }
                    catch (IOException) { }
                    catch (UnauthorizedAccessException) { }
                }
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return null;
        }

        private Task<bool> PickRom()
        {
            var dialog = new OpenFileDialog {
                Title = "Selecione a ROM usada na recompilação",
                Filter = "Cartucho Game Boy Advance|*.gba|Todos os arquivos|*.*",
                CheckFileExists = true
            };
            return dialog.ShowDialog(window) == true ? SelectRom(dialog.FileName) : Task.FromResult(false);
        }

        private async Task<bool> SelectRom(string path)
        {
            SetWorking(true, "Conferindo a ROM…");
            string issue = null;
            try {
                string fullPath = Path.GetFullPath(path);
                await Task.Run(() => { using (OpenRom(fullPath)) { } });
                rom = fullPath;
                return true;
            }
            catch (Exception error) {
                if (!(error is IOException || error is UnauthorizedAccessException || error is ArgumentException)) throw;
                issue = error.Message;
                return false;
            }
            finally {
                SetWorking(false, issue ?? RomStatus());
            }
        }

        private FileStream OpenRom(string path)
        {
            var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
            try {
                if (file.Length == package.Settings.RomSize) {
                    using (var sha = SHA256.Create())
                        if (BitConverter.ToString(sha.ComputeHash(file)).Replace("-", "")
                            .Equals(package.Settings.RomSha256, StringComparison.OrdinalIgnoreCase))
                            return file;
                }
                throw new IOException("A ROM selecionada é diferente da versão usada na recompilação.");
            }
            catch {
                file.Dispose();
                throw;
            }
        }

        private async Task Play()
        {
            if (working || rom == null && !await PickRom()) return;
            SetWorking(true, "Iniciando o jogo…");
            string local = Environment.GetEnvironmentVariable("LOCALAPPDATA");
            if (string.IsNullOrWhiteSpace(local))
                local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string data = Path.Combine(local,
                "HOLO", "GBA", "saves");
            string save = Path.Combine(data, package.Settings.RomSha256 + ".sav");
            string work = Path.Combine(Path.GetTempPath(), "holo-gba-play-" + Guid.NewGuid().ToString("N"));
            string runtime = Path.Combine(work, "gba-runtime.exe");
            string code = Path.Combine(work, "cartridge.dll");
            string issue = null;
            try {
                Directory.CreateDirectory(data);
                using (LockSave(save + ".lock"))
                using (await Task.Run(() => OpenRom(rom))) {
                    Directory.CreateDirectory(work);
                    await Task.Run(() => package.Extract(runtime, code));
                    var start = new ProcessStartInfo(runtime, string.Join(" ", new[] {
                        "play", rom, "--no-bios", "--holo-library", code, "--holo-save", save, "--status"
                    }.Select(Quote).ToArray())) {
                        WorkingDirectory = work, UseShellExecute = false, CreateNoWindow = true,
                        RedirectStandardOutput = true, RedirectStandardError = true,
                        StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8
                    };
                    using (var process = Process.Start(start)) {
                        Task<string> errors = ReadErrors(process.StandardError);
                        Task lifecycle = Observe(process.StandardOutput);
                        await Task.Run(() => process.WaitForExit());
                        await lifecycle;
                        string diagnostic = await errors;
                        if (process.ExitCode != 0)
                            throw new IOException(string.IsNullOrEmpty(diagnostic) ? "O jogo encerrou com erro." : diagnostic);
                    }
                }
            }
            catch (Exception error) {
                if (!(error is IOException || error is UnauthorizedAccessException || error is Win32Exception)) throw;
                issue = error.Message;
            }
            finally {
                DeleteTemporary(runtime, code, work);
                if (!window.IsVisible) window.Show();
                window.Activate();
                SetWorking(false, issue ?? RomStatus());
            }
            if (issue != null) MessageBox.Show(window, issue, "Erro ao iniciar o jogo", MessageBoxButton.OK, MessageBoxImage.Error);
        }

        private static FileStream LockSave(string path)
        {
            try { return new FileStream(path, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None); }
            catch (IOException error) {
                throw new IOException("O save está em uso ou indisponível. Confira se o jogo já está aberto.", error);
            }
        }

        private async Task Observe(StreamReader output)
        {
            string line;
            while ((line = await output.ReadLineAsync()) != null)
                if (line == "STATUS playing" && window.IsVisible) window.Hide();
        }

        private static async Task<string> ReadErrors(StreamReader reader)
        {
            var log = new StringBuilder();
            string line;
            while ((line = await reader.ReadLineAsync()) != null) {
                log.AppendLine(line);
                if (log.Length > 3000) log.Remove(0, log.Length - 3000);
            }
            return log.ToString().Trim();
        }

        private static void DeleteTemporary(string runtime, string code, string work)
        {
            try {
                File.Delete(runtime);
                File.Delete(code);
                if (Directory.Exists(work)) Directory.Delete(work);
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }

        private static string Quote(string text)
        {
            return "\"" + Regex.Replace(text, @"(\\*)(\""|$)", match =>
                new string('\\', match.Groups[1].Length * 2 + match.Groups[2].Length) + match.Groups[2].Value) + "\"";
        }

        private string RomStatus() { return rom == null ? "Selecione a ROM original para jogar." : Path.GetFileName(rom); }

        private void SetWorking(bool value, string status)
        {
            working = value;
            menu.Play.IsEnabled = menu.ChooseRom.IsEnabled = menu.Exit.IsEnabled = !value;
            menu.Status.Text = status;
            menu.Status.ToolTip = status;
        }
    }

    internal sealed class EmbeddedGame
    {
        private const int BinaryLimit = 256 * 1024 * 1024;
        private const string Marker = "HOLO-GBA-EXE-001";
        private readonly long archiveLength, runtimeOffset;
        private readonly int runtimeLength, codeLength;
        internal readonly string FileName;
        internal readonly GbaLaunchSettings Settings;

        internal EmbeddedGame(string fileName)
        {
            FileName = fileName;
            using (var file = File.OpenRead(fileName))
            using (var read = new BinaryReader(file, Encoding.UTF8)) {
                archiveLength = file.Length;
                if (file.Length < 32) throw InvalidPackage();
                file.Position = file.Length - 32;
                long stub = read.ReadUInt32();
                long runtime = read.ReadUInt32();
                long code = read.ReadUInt32();
                long manifest = read.ReadUInt32();
                if (Encoding.ASCII.GetString(read.ReadBytes(16)) != Marker
                    || stub < 64 || stub > BinaryLimit || runtime < 64 || runtime > BinaryLimit
                    || code < 64 || code > BinaryLimit || manifest <= 0 || manifest > 8192
                    || stub + runtime + code + manifest != file.Length - 32)
                    throw InvalidPackage();
                runtimeOffset = stub;
                runtimeLength = (int)runtime;
                codeLength = (int)code;
                file.Position = stub + runtime + code;
                using (var json = new MemoryStream(read.ReadBytes((int)manifest)))
                    Settings = (GbaLaunchSettings)new DataContractJsonSerializer(typeof(GbaLaunchSettings)).ReadObject(json);
                if (Settings == null || GbaPalette.Find(Settings.Palette) == null
                    || !Regex.IsMatch(Settings.RomSha256 ?? "", @"\A[0-9a-f]{64}\z")
                    || Settings.RomSize < 192 || Settings.RomSize > 32 * 1024 * 1024)
                    throw InvalidPackage();
            }
        }

        internal void Extract(string runtime, string code)
        {
            using (var file = File.OpenRead(FileName)) {
                if (file.Length != archiveLength) throw InvalidPackage();
                file.Position = runtimeOffset;
                Copy(file, runtime, runtimeLength);
                Copy(file, code, codeLength);
            }
        }

        private static void Copy(Stream source, string path, int remaining)
        {
            using (var output = new FileStream(path, FileMode.CreateNew)) {
                var buffer = new byte[128 * 1024];
                while (remaining > 0) {
                    int count = source.Read(buffer, 0, Math.Min(buffer.Length, remaining));
                    if (count == 0) throw InvalidPackage();
                    output.Write(buffer, 0, count);
                    remaining -= count;
                }
            }
        }

        private static IOException InvalidPackage() { return new IOException("Este executável GBA está incompleto ou danificado."); }
    }
}
