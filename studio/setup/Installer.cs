using Microsoft.Win32;
using System;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;

namespace HoloStudio
{
    /// <summary>
    /// Per-user installation of the HOLO Studio, with the same rules as studio/setup.ps1: no administrator
    /// rights, files under %LOCALAPPDATA%\Programs\HOLO Studio, and user data preserved on uninstall.
    /// </summary>
    internal static class Installer
    {
        internal const string SelfName = "HoloStudioSetup.exe";
        private const string ProgId = "PedroVitor.HoloStudio";
        private const string DropId = "{A98A9FBC-91E6-4CBD-A85B-9ABE8D539716}";
        private const string DropClass = @"Software\Classes\CLSID\" + DropId;
        private const string DropHandler = @"Software\Classes\" + ProgId + @"\shellex\DropHandler";
        private const string UninstallKey = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\HoloStudio";
        private const string MarkerName = ".holo-studio-install";
        private static readonly string[] Payload = { "HoloStudio.exe", "holo.exe", "LICENSE", "studio.md", "cli.md",
            "compatibilidade.md", "format-v0.8.md", "snapshots.md", "chameleon.md", "REVERSE_ENGINE.md", "CHANGELOG.md", "components.md" };
        private static readonly string[] GamePayload = { "holo-gba-recomp.exe", "holo-n64-runtime.exe",
            "mupen64plus_next_libretro.dll", "N64Recomp.exe", "REVERSE-LICENSES.txt" };
        private static readonly string[][] Verbs = {
            new[] { @"Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloExtractHere", "Extrair aqui", "--explorer-extract-here" },
            new[] { @"Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloExtractTo", "Extrair para nova pasta", "--explorer-extract-to" },
            new[] { @"Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloSnapshot", "Adicionar snapshot…", "--snapshot-add" },
            new[] { @"Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloMount", "Montar como unidade", "--explorer-mount" },
            new[] { @"Software\Classes\SystemFileAssociations\.rar\shell\PedroVitor.HoloExtractHere", "Extrair aqui com HOLO", "--explorer-extract-here" },
            new[] { @"Software\Classes\SystemFileAssociations\.rar\shell\PedroVitor.HoloExtractTo", "Extrair com HOLO para nova pasta", "--explorer-extract-to" },
            new[] { @"Software\Classes\SystemFileAssociations\.zip\shell\PedroVitor.HoloExtractHere", "Extrair aqui com HOLO", "--explorer-extract-here" },
            new[] { @"Software\Classes\SystemFileAssociations\.zip\shell\PedroVitor.HoloExtractTo", "Extrair com HOLO para nova pasta", "--explorer-extract-to" },
            new[] { @"Software\Classes\SystemFileAssociations\.7z\shell\PedroVitor.HoloExtractHere", "Extrair aqui com HOLO", "--explorer-extract-here" },
            new[] { @"Software\Classes\SystemFileAssociations\.7z\shell\PedroVitor.HoloExtractTo", "Extrair com HOLO para nova pasta", "--explorer-extract-to" },
            new[] { @"Software\Classes\SystemFileAssociations\.gz\shell\PedroVitor.HoloExtractHere", "Extrair aqui com HOLO", "--explorer-extract-here" },
            new[] { @"Software\Classes\SystemFileAssociations\.gz\shell\PedroVitor.HoloExtractTo", "Extrair com HOLO para nova pasta", "--explorer-extract-to" },
        };
        private static readonly string[] PackMenus = { @"Software\Classes\*\shell\PedroVitor.Holo", @"Software\Classes\Directory\shell\PedroVitor.Holo" };
        private static readonly string[] Legacy = {
            @"Software\Classes\*\shell\PedroVitor.HoloPack", @"Software\Classes\Directory\shell\PedroVitor.HoloPack",
            @"Software\Classes\SystemFileAssociations\.holo\shell\PedroVitor.HoloExtract"
        };
        private static readonly string[] EmptyCandidates = {
            @"Software\Classes\SystemFileAssociations\.holo\shell", @"Software\Classes\SystemFileAssociations\.holo",
            @"Software\Classes\SystemFileAssociations\.rar\shell", @"Software\Classes\SystemFileAssociations\.rar",
            @"Software\Classes\SystemFileAssociations\.zip\shell", @"Software\Classes\SystemFileAssociations\.zip",
            @"Software\Classes\SystemFileAssociations\.7z\shell", @"Software\Classes\SystemFileAssociations\.7z",
            @"Software\Classes\SystemFileAssociations\.gz\shell", @"Software\Classes\SystemFileAssociations\.gz",
            @"Software\Classes\.holo\OpenWithProgids", @"Software\Classes\.holo"
        };

        internal static string Root
        {
            get {
                return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "HOLO Studio");
            }
        }

        internal static string Version
        {
            get {
                var attribute = Assembly.GetExecutingAssembly().GetCustomAttribute<AssemblyInformationalVersionAttribute>();
                return attribute == null ? "dev" : attribute.InformationalVersion;
            }
        }

        private static string Exe { get { return Path.Combine(Root, "HoloStudio.exe"); } }

        internal static bool Installed { get { return File.Exists(Path.Combine(Root, MarkerName)); } }

        /// <summary>The installed version recorded in the Windows app list, or null.</summary>
        internal static string InstalledVersion
        {
            get {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(UninstallKey))
                    return key == null ? null : key.GetValue("DisplayVersion") as string;
            }
        }

        internal static void Install(bool associate, bool explorerMenu, Action<string> report)
        {
            if (!Environment.Is64BitOperatingSystem)
                throw new IOException("O HOLO Studio requer o Windows de 64 bits.");
            if (Directory.Exists(Root) && !Installed && Directory.GetFileSystemEntries(Root).Length > 0)
                throw new IOException("A pasta " + Root + " contém arquivos de outra instalação.");
            report("Copiando os arquivos…");
            Directory.CreateDirectory(Root);
            Assembly assembly = Assembly.GetExecutingAssembly();
            CopyProgramFiles(Root);
            string self = Process.GetCurrentProcess().MainModule.FileName;
            string installedSelf = Path.Combine(Root, SelfName);
            if (!string.Equals(Path.GetFullPath(self), installedSelf, StringComparison.OrdinalIgnoreCase)) {
                File.Copy(self, installedSelf + ".new", true);
                Replace(installedSelf + ".new", installedSelf);
            }
            string legacyScript = Path.Combine(Root, "setup.ps1");
            if (File.Exists(legacyScript))
                File.Delete(legacyScript);
            File.WriteAllText(Path.Combine(Root, MarkerName), ProgId);

            report("Registrando no Windows…");
            CreateShortcut();
            Register(installedSelf);
            if (explorerMenu) AddVerbs();
            else {
                RemoveKeys(Verbs);
                RemoveKeys(PackMenus);
            }
            RemoveKeys(Legacy);
            if (associate) Associate(); else RemoveAssociation();
            string library = associate && explorerMenu ? CopyDropLibrary(assembly) : null;
            ConfigureDrop(library);
            RemoveOldDropLibraries(library);
            RemoveEmptyKeys();
            NotifyShell();
        }

        internal static void CopyProgramFiles(string directory)
        {
            Assembly assembly = Assembly.GetExecutingAssembly();
            bool includesGames = assembly.GetManifestResourceInfo("payload/" + GamePayload[0]) != null;
            foreach (string name in includesGames ? Payload.Concat(GamePayload) : Payload) {
                string target = Path.Combine(directory, name), staging = target + ".new";
                using (Stream source = assembly.GetManifestResourceStream("payload/" + name)) {
                    if (source == null) throw new IOException("Arquivo ausente no instalador: " + name);
                    using (FileStream output = File.Create(staging))
                        source.CopyTo(output);
                }
                Replace(staging, target);
            }
        }

        // Moves a staged file into place; a running Studio keeps its executable locked.
        private static void Replace(string staging, string target)
        {
            try {
                if (File.Exists(target)) File.Replace(staging, target, null);
                else File.Move(staging, target);
            } catch (UnauthorizedAccessException) {
                File.Delete(staging);
                throw new IOException("Feche o HOLO Studio e tente de novo: " + Path.GetFileName(target) + " está em uso.");
            } catch (IOException) {
                File.Delete(staging);
                throw new IOException("Feche o HOLO Studio e tente de novo: " + Path.GetFileName(target) + " está em uso.");
            }
        }

        internal static void Uninstall(Action<string> report)
        {
            if (!Installed)
                throw new IOException("O HOLO Studio não está instalado para este usuário.");
            report("Removendo os comandos e a associação…");
            RemoveKeys(Verbs);
            RemoveKeys(PackMenus);
            RemoveKeys(Legacy);
            ConfigureDrop(null);
            RemoveAssociation();
            RemoveOldDropLibraries(null);
            RemoveEmptyKeys();
            Registry.CurrentUser.DeleteSubKeyTree(UninstallKey, false);
            string shortcut = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "HOLO Studio.lnk");
            if (File.Exists(shortcut))
                File.Delete(shortcut);
            report("Removendo os arquivos…");
            foreach (string name in Payload.Concat(GamePayload).Concat(new[] { "setup.ps1", SelfName })) {
                string path = Path.Combine(Root, name);
                try {
                    if (File.Exists(path))
                        File.Delete(path);
                } catch (UnauthorizedAccessException) {
                    throw new IOException("Feche o HOLO Studio e tente de novo: " + name + " está em uso.");
                }
            }
            File.Delete(Path.Combine(Root, MarkerName));
            if (Directory.GetFileSystemEntries(Root).Length == 0)
                Directory.Delete(Root);
            NotifyShell();
        }

        private static void Register(string setup)
        {
            long bytes = 0;
            foreach (string file in Directory.GetFiles(Root))
                bytes += new FileInfo(file).Length;
            using (RegistryKey key = Registry.CurrentUser.CreateSubKey(UninstallKey)) {
                key.SetValue("DisplayName", "HOLO Studio");
                key.SetValue("DisplayVersion", Version);
                key.SetValue("Publisher", "HOLO Archiver");
                key.SetValue("DisplayIcon", Exe);
                key.SetValue("InstallLocation", Root);
                key.SetValue("UninstallString", "\"" + setup + "\" --uninstall");
                key.SetValue("QuietUninstallString", "\"" + setup + "\" --uninstall --quiet");
                key.SetValue("NoModify", 1, RegistryValueKind.DWord);
                key.SetValue("NoRepair", 1, RegistryValueKind.DWord);
                key.SetValue("EstimatedSize", (int)(bytes / 1024), RegistryValueKind.DWord);
            }
        }

        private static void CreateShortcut()
        {
            Type type = Type.GetTypeFromProgID("WScript.Shell");
            object shell = Activator.CreateInstance(type);
            try {
                string path = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "HOLO Studio.lnk");
                object link = type.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell, new object[] { path });
                try {
                    Type linkType = link.GetType();
                    linkType.InvokeMember("TargetPath", BindingFlags.SetProperty, null, link, new object[] { Exe });
                    linkType.InvokeMember("WorkingDirectory", BindingFlags.SetProperty, null, link, new object[] { Root });
                    linkType.InvokeMember("Save", BindingFlags.InvokeMethod, null, link, null);
                } finally { Marshal.ReleaseComObject(link); }
            } finally { Marshal.ReleaseComObject(shell); }
        }

        private static void AddVerbs()
        {
            foreach (string path in PackMenus)
                using (RegistryKey menu = Registry.CurrentUser.CreateSubKey(path)) {
                    menu.SetValue("MUIVerb", "HOLO");
                    menu.SetValue("Icon", "\"" + Exe + "\",0");
                    menu.SetValue("SubCommands", "");
                    using (RegistryKey shell = menu.CreateSubKey("shell")) {
                        AddVerb(shell, "01Options", "Adicionar para o arquivo…", "--explorer-pack-options");
                        AddVerb(shell, "02Quick", "Adicionar para .holo", "--explorer-pack");
                    }
                }
            foreach (string[] verb in Verbs)
                AddVerb(Registry.CurrentUser, verb[0], verb[1], verb[2]);
        }

        private static void AddVerb(RegistryKey parent, string path, string label, string mode)
        {
            using (RegistryKey key = parent.CreateSubKey(path)) {
                    key.SetValue("", label);
                    key.SetValue("Icon", "\"" + Exe + "\",0");
                    key.SetValue("MultiSelectModel", mode == "--snapshot-add" ? "Single" : "Player");
                    if (path.Contains(@"\.gz\shell\"))
                        key.SetValue("AppliesTo", "System.FileName:~\"*.tar.gz\"");
                    using (RegistryKey command = key.CreateSubKey("command"))
                        command.SetValue("", "\"" + Exe + "\" " + mode + " \"%1\"");
                }
        }

        private static string CopyDropLibrary(Assembly assembly)
        {
            var native = Registry.GetValue(@"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
                "PROCESSOR_ARCHITECTURE", null) as string;
            if (!string.Equals(native, "AMD64", StringComparison.OrdinalIgnoreCase))
                return null;
            using (Stream resource = assembly.GetManifestResourceStream("payload/HoloExplorer.dll")) {
                if (resource == null)
                    return null;
                using (var data = new MemoryStream())
                using (var sha = System.Security.Cryptography.SHA256.Create()) {
                    resource.CopyTo(data);
                    byte[] bytes = data.ToArray();
                    string key = BitConverter.ToString(sha.ComputeHash(bytes), 0, 16).Replace("-", "").ToLowerInvariant();
                    string target = Path.Combine(Root, "HoloExplorer." + key + ".dll");
                    if (!File.Exists(target)) {
                        File.WriteAllBytes(target + ".new", bytes);
                        Replace(target + ".new", target);
                    }
                    return target;
                }
            }
        }

        private static void ConfigureDrop(string library)
        {
            if (library == null) {
                Registry.CurrentUser.DeleteSubKeyTree(DropHandler, false);
                Registry.CurrentUser.DeleteSubKeyTree(DropClass, false);
                return;
            }
            using (RegistryKey server = Registry.CurrentUser.CreateSubKey(DropClass + @"\InprocServer32")) {
                server.SetValue("", library);
                server.SetValue("ThreadingModel", "Apartment");
            }
            using (RegistryKey handler = Registry.CurrentUser.CreateSubKey(DropHandler))
                handler.SetValue("", DropId);
        }

        private static void RemoveOldDropLibraries(string keep)
        {
            foreach (string path in Directory.GetFiles(Root, "HoloExplorer.*.dll")) {
                if (string.Equals(path, keep, StringComparison.OrdinalIgnoreCase)
                    || !System.Text.RegularExpressions.Regex.IsMatch(Path.GetFileName(path), @"^HoloExplorer\.[a-f0-9]{32}\.dll$"))
                    continue;
                // Explorer may still have an older handler loaded when updating or uninstalling.
                try { File.Delete(path); } catch (IOException) { } catch (UnauthorizedAccessException) { }
            }
        }

        private static void Associate()
        {
            using (RegistryKey key = Registry.CurrentUser.CreateSubKey(@"Software\Classes\" + ProgId)) {
                key.SetValue("", "Arquivo HOLO");
                using (RegistryKey icon = key.CreateSubKey("DefaultIcon"))
                    icon.SetValue("", "\"" + Exe + "\",0");
                using (RegistryKey command = key.CreateSubKey(@"shell\open\command"))
                    command.SetValue("", "\"" + Exe + "\" \"%1\"");
            }
            using (RegistryKey key = Registry.CurrentUser.CreateSubKey(@"Software\Classes\.holo\OpenWithProgids"))
                key.SetValue(ProgId, "");
        }

        private static void RemoveAssociation()
        {
            using (RegistryKey key = Registry.CurrentUser.OpenSubKey(@"Software\Classes\.holo\OpenWithProgids", true))
                if (key != null)
                    key.DeleteValue(ProgId, false);
            Registry.CurrentUser.DeleteSubKeyTree(@"Software\Classes\" + ProgId, false);
        }

        private static void RemoveKeys(string[][] verbs)
        {
            foreach (string[] verb in verbs)
                Registry.CurrentUser.DeleteSubKeyTree(verb[0], false);
        }

        private static void RemoveKeys(string[] paths)
        {
            foreach (string path in paths)
                Registry.CurrentUser.DeleteSubKeyTree(path, false);
        }

        private static void RemoveEmptyKeys()
        {
            foreach (string path in EmptyCandidates) {
                bool empty;
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(path)) {
                    if (key == null)
                        continue;
                    empty = key.SubKeyCount == 0 && key.ValueCount == 0;
                }
                if (empty)
                    Registry.CurrentUser.DeleteSubKey(path, false);
            }
        }

        [DllImport("shell32.dll")]
        private static extern void SHChangeNotify(int eventId, uint flags, IntPtr first, IntPtr second);

        private static void NotifyShell()
        {
            SHChangeNotify(0x08000000, 0, IntPtr.Zero, IntPtr.Zero);
        }
    }
}
