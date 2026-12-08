using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading.Tasks;

namespace HoloStudio
{
    /// <summary>
    /// Engine-backed writes. Every result is produced in a hidden staging folder next to the destination and
    /// moved into place only after the engine succeeds, so failures and cancellation never leave partial output.
    /// Existing files are never replaced.
    /// </summary>
    internal static class Files
    {
        internal const string StagingPrefix = ".holo-studio-";

        internal static bool Exists(string path)
        {
            return File.Exists(path) || Directory.Exists(path);
        }

        /// <summary>"nome (2).ext" style names, as the Windows Explorer uses for copies.</summary>
        internal static string Unique(string folder, string name, bool file)
        {
            string candidate = Path.Combine(folder, name);
            if (!Exists(candidate))
                return candidate;
            string stem = file ? Path.GetFileNameWithoutExtension(name) : name;
            string extension = file ? Path.GetExtension(name) : "";
            if (stem.Length == 0) {
                stem = name;
                extension = "";
            }
            for (int number = 2; ; number++) {
                candidate = Path.Combine(folder, stem + " (" + number.ToString(CultureInfo.InvariantCulture) + ")" + extension);
                if (!Exists(candidate))
                    return candidate;
            }
        }

        /// <summary>The archive name WinRAR-style tools derive from a file or folder: "relatorio.txt" → "relatorio".</summary>
        internal static string ArchiveStem(string source)
        {
            string trimmed = source.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
            string name = Path.GetFileName(trimmed);
            if (File.Exists(trimmed)) {
                string stem = Path.GetFileNameWithoutExtension(name);
                if (stem.Length > 0)
                    return stem;
            }
            return name;
        }

        /// <summary>Folder name for "extract to folder": the archive name without its extension.</summary>
        internal static string FolderStem(string archive)
        {
            string name = Path.GetFileName(archive);
            string stem = name.EndsWith(".tar.gz", StringComparison.OrdinalIgnoreCase)
                ? name.Substring(0, name.Length - ".tar.gz".Length) : Path.GetFileNameWithoutExtension(name);
            return stem.Length > 0 ? stem : name;
        }

        internal static string CreateStaging(string folder)
        {
            string staging = Path.Combine(folder, StagingPrefix + Guid.NewGuid().ToString("N"));
            DirectoryInfo info = Directory.CreateDirectory(staging);
            info.Attributes |= FileAttributes.Hidden;
            return staging;
        }

        internal static void DeleteStaging(string staging)
        {
            try {
                if (Directory.Exists(staging))
                    Directory.Delete(staging, true);
            } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }

        /// <summary>Runs a writing command into staging and publishes the result at a new path.</summary>
        internal static async Task<string> WriteNew(Engine engine, string destination, Func<string, string[]> args, bool folder,
            IProgress<EngineProgress> progress = null)
        {
            if (Exists(destination))
                throw new IOException(L.F("O destino já existe: {0}", destination));
            string parent = Path.GetDirectoryName(destination);
            if (string.IsNullOrEmpty(parent) || !Directory.Exists(parent))
                throw new IOException(L.T("A pasta de destino não existe."));
            string staging = CreateStaging(parent);
            try {
                string output = Path.Combine(staging, "output");
                string result = await engine.Read(progress, args(output));
                if (folder) Directory.Move(output, destination);
                else File.Move(output, destination);
                return result;
            } finally { DeleteStaging(staging); }
        }

        /// <summary>Top-level names in a staged tree that already exist in the destination.</summary>
        internal static List<string> Conflicts(IEnumerable<string> names, string destination)
        {
            return names.Where(name => Exists(Path.Combine(destination, name))).ToList();
        }

        /// <summary>
        /// Moves every top-level item of a staged folder into an existing destination. With keepBoth, an item
        /// whose name is taken receives a numbered name; otherwise the move stops before touching anything.
        /// </summary>
        internal static List<string> Place(string staged, string destination, bool keepBoth)
        {
            var moves = new List<KeyValuePair<string, string>>();
            foreach (string source in Directory.EnumerateFileSystemEntries(staged)) {
                string name = Path.GetFileName(source);
                bool file = File.Exists(source);
                string target = Path.Combine(destination, name);
                if (Exists(target)) {
                    if (!keepBoth)
                        throw new IOException(L.F("Já existe um item chamado {0} no destino.", name));
                    target = Unique(destination, name, file);
                }
                moves.Add(new KeyValuePair<string, string>(source, target));
            }
            var placed = new List<string>();
            foreach (KeyValuePair<string, string> move in moves) {
                string target = Exists(move.Value) ? Unique(destination, Path.GetFileName(move.Value), File.Exists(move.Key))
                    : move.Value;
                if (File.Exists(move.Key)) File.Move(move.Key, target);
                else Directory.Move(move.Key, target);
                placed.Add(target);
            }
            return placed;
        }

        internal static string Describe(List<string> names)
        {
            const int shown = 4;
            string list = string.Join(", ", names.Take(shown));
            if (names.Count > shown)
                list = L.F("{0} e mais {1}", list, (names.Count - shown).ToString(CultureInfo.InvariantCulture));
            return list;
        }
    }
}
