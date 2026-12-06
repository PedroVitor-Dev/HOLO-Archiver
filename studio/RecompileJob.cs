using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Text;
using System.Threading.Tasks;
using System.Windows;

namespace HoloStudio
{
    internal sealed class RecompileSource
    {
        private static readonly HashSet<string> ExecutableExtensions = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
            { ".bin", ".elf", ".nro", ".nso", ".self", ".sprx", ".dol", ".xex", ".gba" };

        internal readonly string Path, Entry;

        internal static bool LooksExecutable(string name)
        {
            int dot = name.LastIndexOf('.');
            return dot >= 0 && ExecutableExtensions.Contains(name.Substring(dot));
        }

        internal RecompileSource(string path, string entry)
        {
            Path = path;
            Entry = entry;
        }

        internal string Name
        {
            get {
                string name = Entry ?? Path.TrimEnd(System.IO.Path.DirectorySeparatorChar, '/');
                return name.Substring(name.LastIndexOfAny(new[] { '/', '\\' }) + 1);
            }
        }

        internal string FullName { get { return Entry == null ? Path : Path + " · " + Entry; } }
        internal bool IsGba { get { return Name.EndsWith(".gba", StringComparison.OrdinalIgnoreCase); } }

        internal async Task<ReverseReport> Inspect(Engine engine)
        {
            var args = new List<string> { "reverse", "inspect", Path, "--json" };
            return Parse<ReverseReport>(await Read(engine, args));
        }

        internal async Task<RecompilePlan> Analyze(Engine engine, RecompileOptions options)
        {
            var args = ProgramArguments("plan", options);
            args.Add("--json");
            return Parse<RecompilePlan>(await Read(engine, args));
        }

        internal async Task<GbaCartridge> InspectGba(Engine engine)
        {
            return Parse<GbaCartridge>(await engine.Read(GbaArguments("inspect")));
        }

        internal async Task<GbaBuildReport> BuildGba(Engine engine, string destination, GbaBuildSettings settings, Func<string, bool> observe)
        {
            var values = new List<string> { destination, "--backend", settings.Backend, "--compiler", settings.Compiler,
                "--title", settings.Title, "--subtitle", settings.Subtitle, "--play-label", settings.PlayLabel,
                "--palette", settings.Palette, "--progress", "--cancel-on-eof" };
            if (settings.Artwork != null) values.AddRange(new[] { "--art", settings.Artwork });
            var args = GbaArguments("build", values.ToArray());
            EngineReply reply = await engine.RunObserved(observe, args);
            if (reply.ExitCode != 0) throw new IOException(reply.Error.Trim(), reply.ExitCode);
            return Parse<GbaBuildReport>(reply.Output);
        }

        private string[] GbaArguments(string verb, params string[] values)
        {
            var args = new List<string> { "reverse", "gba", verb, Path };
            args.AddRange(values);
            if (Entry == null) return args.ToArray();
            args.AddRange(new[] { "--entry", Entry });
            return Paths.Reader(args.ToArray());
        }

        internal Task<string> Run(Engine engine, string verb, RecompileOptions options, string destination, string compiler)
        {
            var args = ProgramArguments(verb, options);
            if (destination != null) args.Insert(4, destination);
            if (!string.IsNullOrWhiteSpace(compiler) && (verb == "build" || verb == "llvm"))
                args.AddRange(new[] { "--compiler", compiler.Trim() });
            return Read(engine, args);
        }

        private List<string> ProgramArguments(string verb, RecompileOptions options)
        {
            var args = new List<string> { "reverse", "program", verb, Path };
            if (!string.IsNullOrEmpty(options.Address))
                args.AddRange(new[] { "--address", options.Address });
            foreach (string target in options.Targets)
                args.AddRange(new[] { "--target-address", target });
            if (options.MapElf) args.Add("--map-elf");
            return args;
        }

        private Task<string> Read(Engine engine, List<string> args)
        {
            if (Entry == null)
                return engine.Read(args.ToArray());
            args.AddRange(new[] { "--entry", Entry });
            return engine.Read(Paths.Reader(args.ToArray()));
        }

        private static T Parse<T>(string json)
        {
            using (var stream = new MemoryStream(Encoding.UTF8.GetBytes(json)))
                return (T)new DataContractJsonSerializer(typeof(T)).ReadObject(stream);
        }
    }

    internal sealed class RecompileOptions
    {
        internal readonly string Address;
        internal readonly string[] Targets;
        internal readonly bool MapElf;

        internal RecompileOptions(string address, string targets, bool mapElf)
        {
            Address = address.Trim();
            Targets = targets.Split((char[])null, StringSplitOptions.RemoveEmptyEntries);
            MapElf = mapElf;
        }

        internal string Validate(bool hasDefault)
        {
            if (Address.Length == 0 && !hasDefault)
                return "Informe o endereço inicial do código que deseja recompilar.";
            if (Address.Length != 0 && !AlignedAddress(Address))
                return "Informe um endereço inicial alinhado a 4 bytes, em decimal ou com prefixo 0x.";
            if (Targets.Length > 64 || Targets.Any(target => !AlignedAddress(target)))
                return "Informe até 64 destinos indiretos alinhados a 4 bytes, separados por espaços.";
            return null;
        }

        private static bool AlignedAddress(string text)
        {
            bool hex = text.StartsWith("0x", StringComparison.OrdinalIgnoreCase);
            ulong value;
            return ulong.TryParse(hex ? text.Substring(2) : text, hex ? NumberStyles.AllowHexSpecifier : NumberStyles.None,
                CultureInfo.InvariantCulture, out value) && value % 4 == 0;
        }
    }

    [DataContract]
    internal sealed class RecompilePlan
    {
        [DataMember(Name = "entry")] public ulong Entry { get; set; }
        [DataMember(Name = "instructions")] public int Instructions { get; set; }
        [DataMember(Name = "blocks")] public int Blocks { get; set; }
        [DataMember(Name = "direct_calls")] public int DirectCalls { get; set; }
        [DataMember(Name = "indirect_calls")] public int IndirectCalls { get; set; }
        [DataMember(Name = "indirect_jumps")] public int IndirectJumps { get; set; }
        [DataMember(Name = "mapped_segments")] public int MappedSegments { get; set; }
    }

    internal static class RecompileCompiler
    {
        internal static string Browse(Window owner)
        {
            var picker = new OpenFileDialog {
                Title = "Escolha um compilador instalado",
                Filter = "Clang ou MSVC|clang*.exe;cl.exe"
            };
            return picker.ShowDialog(owner) == true ? picker.FileName : null;
        }

        internal static bool IsClang(string path)
        {
            string name = Path.GetFileNameWithoutExtension(path);
            if (name.Equals("clang", StringComparison.OrdinalIgnoreCase))
                return true;
            const string prefix = "clang-";
            return name.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)
                && name.Length > prefix.Length && name.Substring(prefix.Length).All(c => (c >= '0' && c <= '9') || c == '.');
        }

        internal static string OnPath(bool clangOnly)
        {
            string[] folders = (Environment.GetEnvironmentVariable("PATH") ?? "").Split(Path.PathSeparator);
            foreach (string name in clangOnly ? new[] { "clang.exe" } : new[] { "clang.exe", "cl.exe" }) {
                foreach (string item in folders) {
                    string folder = item.Trim().Trim('"');
                    try {
                        if (folder.Length < 3 || !Path.IsPathRooted(folder) || folder[1] == ':' && folder[2] != '\\' && folder[2] != '/')
                            continue;
                        string file = Path.Combine(folder, name);
                        if (File.Exists(file)) return file;
                    } catch (ArgumentException) { }
                }
            }
            return null;
        }
    }
}
