using Microsoft.Win32;
using System;
using System.Collections.Generic;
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
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;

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
#if HOLO_N64
        private const string PlatformFolder = "N64", RuntimeFile = "n64-runtime.exe";
        private static string RomFilter { get { return MenuText.Filter("Cartucho Nintendo 64|*.z64;*.v64;*.n64;*.rom|Todos os arquivos|*.*"); } }
        private static readonly string[] Patterns = { "*.z64", "*.v64", "*.n64", "*.rom" };
#else
        private const string PlatformFolder = "GBA", RuntimeFile = "gba-runtime.exe";
        private static string RomFilter { get { return MenuText.Filter("Cartucho Game Boy Advance|*.gba|Todos os arquivos|*.*"); } }
        private static readonly string[] Patterns = { "*.gba" };
#endif
        private readonly EmbeddedGame package;
        private readonly GbaMenuLook menu = new GbaMenuLook();
        private readonly Window window;
        private readonly string data, preferences;
        private GbaOptions options;
        private string rom;
        private bool working;

        [STAThread]
        private static int Main(string[] args)
        {
            GameText.Use();
            try {
                var application = new Application();
                var game = new GbaGame(new EmbeddedGame(Assembly.GetExecutingAssembly().Location),
                    args.Length == 1 ? args[0] : null);
                return application.Run(game.window);
            }
            catch (Exception error) {
                MessageBox.Show(error.Message, MenuText.T("Menu do jogo"), MessageBoxButton.OK, MessageBoxImage.Error);
                return 1;
            }
        }

        private GbaGame(EmbeddedGame package, string initialRom)
        {
            this.package = package;
            string local = Environment.GetEnvironmentVariable("LOCALAPPDATA");
            if (string.IsNullOrWhiteSpace(local))
                local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            data = Path.Combine(local, "HOLO", PlatformFolder);
            preferences = Path.Combine(data, "options-v3.txt");
            options = GbaOptions.Load(preferences, Path.Combine(data, "options-v2.txt"), Path.Combine(data, "options.txt"));
            var settings = package.Settings;
#if HOLO_N64
            menu.UseNintendo64(true);
#endif
            menu.Apply(settings.Title, settings.Subtitle, settings.PlayLabel, GbaPalette.Find(settings.Palette));
            window = new Window {
                Title = settings.Title, Width = 740, Height = 476, MinWidth = 442, MinHeight = 397,
                Background = GbaMenuLook.Brush("#151326"),
                WindowStartupLocation = WindowStartupLocation.CenterScreen,
                UseLayoutRounding = true, AllowDrop = true, Content = menu.Root, FlowDirection = MenuText.Direction
            };
            var assembly = Assembly.GetExecutingAssembly();
            using (var cover = assembly.GetManifestResourceStream("GbaCover.png"))
                if (cover != null) menu.UseArtwork(GbaMenuLook.LoadArtwork(cover));
            using (var icon = assembly.GetManifestResourceStream("GbaIcon.ico")) {
                if (icon != null) {
                    var frames = new IconBitmapDecoder(icon, BitmapCreateOptions.PreservePixelFormat, BitmapCacheOption.OnLoad).Frames;
                    window.Icon = frames.OrderByDescending(frame => frame.PixelWidth).FirstOrDefault();
                }
            }
            menu.Play.Click += async (sender, e) => await Play();
            menu.ChooseRom.Click += async (sender, e) => await PickRom();
            menu.Exit.Click += (sender, e) => window.Close();
            menu.Controls.Click += async (sender, e) => await Configure();
            window.Closing += (sender, e) => { e.Cancel = working; };
            window.Loaded += async (sender, e) => {
                if (initialRom != null) {
                    await SelectRom(initialRom);
                } else {
                    SetWorking(true, MenuText.T("Buscando a ROM ao lado do executável…"));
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
                string folder = Path.GetDirectoryName(package.FileName);
                foreach (string path in Patterns.SelectMany(pattern => Directory.EnumerateFiles(folder, pattern)).Take(64)) {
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
                Title = MenuText.T("Selecione a ROM usada na recompilação"),
                Filter = RomFilter,
                CheckFileExists = true
            };
            return dialog.ShowDialog(window) == true ? SelectRom(dialog.FileName) : Task.FromResult(false);
        }

        private async Task<bool> SelectRom(string path)
        {
            SetWorking(true, MenuText.T("Conferindo a ROM…"));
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
                throw new IOException(MenuText.T("A ROM selecionada é diferente da versão usada na recompilação."));
            }
            catch {
                file.Dispose();
                throw;
            }
        }

        private async Task Play()
        {
            if (working || rom == null && !await PickRom()) return;
            SetWorking(true, MenuText.T("Iniciando o jogo…"));
            string saves = Path.Combine(data, "saves");
            string save = Path.Combine(saves, package.Settings.RomSha256 + ".sav");
            string work = Path.Combine(Path.GetTempPath(), "holo-" + PlatformFolder.ToLowerInvariant() + "-play-" + Guid.NewGuid().ToString("N"));
            string runtime = Path.Combine(work, RuntimeFile);
            string code = Path.Combine(work, "cartridge.dll");
            string issue = null;
            try {
                Directory.CreateDirectory(saves);
                using (LockSave(save + ".lock"))
                using (await Task.Run(() => OpenRom(rom))) {
                    Directory.CreateDirectory(work);
                    await Task.Run(() => package.Extract(runtime, code));
                    var args = new List<string> {
                        "play", rom,
#if HOLO_N64
                        "--holo-title", package.Settings.Title,
                        "--holo-aspect", options.Aspect,
                        "--holo-pause-menu",
#else
                        "--no-bios",
#endif
                        "--holo-library", code, "--holo-save", save,
                        "--holo-controller", options.Controller, "--holo-layout", options.Layout,
                        "--holo-image", options.Image,
                        "--holo-keys", options.Keys, "--holo-turbo-key", options.TurboKey,
                        "--holo-turbo-speed", options.Speed,
                        "--holo-fps", options.Limit, "--holo-vsync", options.Vsync ? "on" : "off", "--status"
                    };
                    if (options.Pad.Length != 0) args.AddRange(new[] { "--holo-pad-map", options.Pad });
                    var start = new ProcessStartInfo(runtime, string.Join(" ", args.Select(Quote).ToArray())) {
                        WorkingDirectory = work, UseShellExecute = false, CreateNoWindow = true,
#if HOLO_N64
                        RedirectStandardInput = true,
#endif
                        RedirectStandardOutput = true, RedirectStandardError = true,
                        StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8
                    };
                    using (var process = Process.Start(start)) {
                        Task<string> errors = ReadErrors(process.StandardError);
                        Task lifecycle = Observe(process);
                        await Task.Run(() => process.WaitForExit());
                        await lifecycle;
                        string diagnostic = await errors;
                        if (process.ExitCode != 0)
                            throw new IOException(string.IsNullOrEmpty(diagnostic) ? MenuText.T("O jogo encerrou com erro.") : diagnostic);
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
            if (issue != null) MessageBox.Show(window, issue, MenuText.T("Erro ao iniciar o jogo"), MessageBoxButton.OK, MessageBoxImage.Error);
        }

        private async Task Configure()
        {
            if (working) return;
            SetWorking(true, MenuText.T("Buscando controles conectados…"));
            List<GbaOption> devices;
            try { devices = await DetectControllers(); }
            finally { SetWorking(false, RomStatus()); }
            SaveOptions(options.Show(window, devices, CapturePad, GbaPalette.Find(package.Settings.Palette)), window);
        }

        private async Task<List<GbaOption>> DetectControllers()
        {
            try { return await Task.Run(() => GbaOptions.Detected(RuntimeCommand(
                new[] { "--holo-gamepads" }, CancellationToken.None))); }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            catch (Win32Exception) { }
            return null;
        }

        private bool SaveOptions(GbaOptions updated, Window owner)
        {
            if (updated == null) return false;
            try {
                updated.Save(preferences);
                options = updated;
                return true;
            }
            catch (Exception error) {
                if (!(error is IOException || error is UnauthorizedAccessException)) throw;
                if (owner == null) MessageBox.Show(error.Message, MenuText.T("Salvar configurações"), MessageBoxButton.OK, MessageBoxImage.Error);
                else MessageBox.Show(owner, error.Message, MenuText.T("Salvar configurações"), MessageBoxButton.OK, MessageBoxImage.Error);
                return false;
            }
        }

        private async Task<string> CapturePad(string device, CancellationToken cancellation)
        {
            string output = await Task.Run(() => RuntimeCommand(
                new[] { "--holo-capture-gamepad", device }, cancellation));
            const string prefix = "button\t";
            string line = output.Split('\n').FirstOrDefault(value => value.StartsWith(prefix, StringComparison.Ordinal));
            return line == null ? null : line.Substring(prefix.Length).Trim();
        }

        private string RuntimeCommand(string[] args, CancellationToken cancellation)
        {
            string work = Path.Combine(Path.GetTempPath(), "holo-" + PlatformFolder.ToLowerInvariant() + "-options-" + Guid.NewGuid().ToString("N"));
            string runtime = Path.Combine(work, RuntimeFile);
            Directory.CreateDirectory(work);
            try {
                package.Extract(runtime, null);
                cancellation.ThrowIfCancellationRequested();
                var start = new ProcessStartInfo(runtime, string.Join(" ", args.Select(Quote).ToArray())) {
                    WorkingDirectory = work, UseShellExecute = false, CreateNoWindow = true,
                    RedirectStandardOutput = true, RedirectStandardError = true,
                    StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8
                };
                using (var process = Process.Start(start))
                using (cancellation.Register(() => StopRuntime(process))) {
                    Task<string> output = process.StandardOutput.ReadToEndAsync();
                    Task<string> errors = ReadErrors(process.StandardError);
                    if (!process.WaitForExit(10000)) {
                        StopRuntime(process);
                        process.WaitForExit();
                        throw new IOException(MenuText.T("O motor excedeu o tempo de leitura do controle."));
                    }
                    cancellation.ThrowIfCancellationRequested();
                    if (process.ExitCode != 0) throw new IOException(errors.GetAwaiter().GetResult());
                    return output.GetAwaiter().GetResult();
                }
            }
            finally { DeleteTemporary(runtime, null, work); }
        }

        private static void StopRuntime(Process process)
        {
            try { if (!process.HasExited) process.Kill(); }
            catch (InvalidOperationException) { }
            catch (Win32Exception) { }
        }

        private static FileStream LockSave(string path)
        {
            try { return new FileStream(path, FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None); }
            catch (IOException error) {
                throw new IOException(MenuText.T("O save está em uso ou indisponível. Confira se o jogo já está aberto."), error);
            }
        }

        private async Task Observe(Process process)
        {
            string line;
            while ((line = await process.StandardOutput.ReadLineAsync()) != null) {
                if (line == "STATUS playing" && window.IsVisible) window.Hide();
#if HOLO_N64
                else if (line == "STATUS pause") await PauseMenu(process);
#endif
            }
        }

#if HOLO_N64
        private async Task PauseMenu(Process process)
        {
            string response = "resume";
            try {
                var devices = await DetectControllers();
                if (process.HasExited) return;
                bool quit = false;
                var updated = options.Show(null, devices, CapturePad, GbaPalette.Find(package.Settings.Palette), () => quit = true);
                if (quit) response = "quit";
                else if (SaveOptions(updated, null)) response = string.Join("\t", new[] { "apply", options.Controller,
                    options.Layout, options.Image, options.Aspect, options.Keys, options.Pad, options.TurboKey,
                    options.Speed, options.Limit, options.Vsync ? "on" : "off" });
            }
            finally {
                if (!process.HasExited) {
                    try { process.StandardInput.WriteLine(response); }
                    catch (IOException) { }
                }
            }
        }
#endif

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
                if (code != null) File.Delete(code);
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

        private string RomStatus() { return rom == null ? MenuText.T("Selecione a ROM original para jogar.") : Path.GetFileName(rom); }

        private void SetWorking(bool value, string status)
        {
            working = value;
            menu.Play.IsEnabled = menu.ChooseRom.IsEnabled = menu.Controls.IsEnabled = menu.Exit.IsEnabled = !value;
            menu.Status.Text = status;
            menu.Status.ToolTip = status;
        }
    }

    internal sealed class EmbeddedGame
    {
        private const int BinaryLimit = 256 * 1024 * 1024;
#if HOLO_N64
        private const string Marker = "HOLO-N64-EXE-001";
        private const int MinRomSize = 0x1004, MaxRomSize = 128 * 1024 * 1024;
#else
        private const string Marker = "HOLO-GBA-EXE-001";
        private const int MinRomSize = 192, MaxRomSize = 32 * 1024 * 1024;
#endif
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
                    || Settings.RomSize < MinRomSize || Settings.RomSize > MaxRomSize)
                    throw InvalidPackage();
            }
        }

        internal void Extract(string runtime, string code)
        {
            using (var file = File.OpenRead(FileName)) {
                if (file.Length != archiveLength) throw InvalidPackage();
                file.Position = runtimeOffset;
                Copy(file, runtime, runtimeLength);
                if (code != null) Copy(file, code, codeLength);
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

        private static IOException InvalidPackage() { return new IOException(MenuText.T("Este executável de jogo está incompleto ou danificado.")); }
    }
}
