using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.IO;
using System.Windows.Media;

namespace HoloStudio
{
    /// <summary>A row of the file list: an archive entry, the parent link or a search hit.</summary>
    public sealed class Item
    {
        public string Name { get; set; }
        public string Path { get; set; }
        public bool IsDirectory { get; set; }
        public bool IsParent { get; set; }
        internal bool External;
        public ulong Size { get; set; }
        public ulong Stored { get; set; }
        public string Hash { get; set; }
        public int Files { get; set; }
        public int Folders { get; set; }
        public ImageSource Icon { get; set; }
        public string TypeName { get; set; }
        public ulong Offset { get; set; }
        public double Score { get; set; }
        public bool IsHit { get; set; }
        public bool Semantic { get; set; }

        public string SizeText { get { return IsParent ? "" : Format.Bytes(Size); } }
        public string SizeExact { get { return IsParent ? null : Format.Exact(Size); } }
        public string StoredText { get { return IsParent || External ? "" : Format.Bytes(Stored); } }
        public string StoredHint
        {
            get {
                if (IsParent || External)
                    return null;
                if (!IsDirectory && Stored == 0 && Size > 0)
                    return L.T("Conteúdo idêntico a blocos já guardados por outra entrada.");
                return L.F("{0} armazenados ({1} do original)", Format.Exact(Stored), Format.Percent(Stored, Size));
            }
        }
        public string ModifiedText { get { return IsParent ? "" : "—"; } }
        public string Folder
        {
            get {
                int slash = Path.LastIndexOf('/');
                return slash < 0 ? "(raiz)" : Path.Substring(0, slash);
            }
        }
        public string PositionText { get { return IsHit ? "byte " + Offset.ToString("N0", Format.Culture) : ""; } }
        public string ScoreText { get { return Semantic ? Score.ToString("0.000", Format.Culture) : "exata"; } }
        public string Hint
        {
            get {
                if (IsParent)
                    return L.T("Subir para a pasta anterior");
                if (IsDirectory)
                    return Path + "\n" + L.F("{0}, {1}", Format.Count(Folders, "pasta", "pastas"), Format.Count(Files, "arquivo", "arquivos"));
                return Path;
            }
        }
    }

    /// <summary>A folder in the tree pane.</summary>
    public sealed class FolderNode : INotifyPropertyChanged
    {
        private bool expanded, selected;
        private ImageSource icon;
        public string Name { get; set; }
        public string Path { get; set; }

        public ImageSource Icon
        {
            get { return icon; }
            set { if (icon != value) { icon = value; Notify("Icon"); } }
        }
        public List<FolderNode> Children { get; private set; }
        public FolderNode Parent { get; set; }
        public event PropertyChangedEventHandler PropertyChanged;

        public FolderNode() { Children = new List<FolderNode>(); }

        public bool IsExpanded
        {
            get { return expanded; }
            set { if (expanded != value) { expanded = value; Notify("IsExpanded"); } }
        }

        public bool IsSelected
        {
            get { return selected; }
            set { if (selected != value) { selected = value; Notify("IsSelected"); } }
        }

        private void Notify(string name)
        {
            if (PropertyChanged != null)
                PropertyChanged(this, new PropertyChangedEventArgs(name));
        }
    }

    /// <summary>Entries of an opened archive, parsed from <c>holo list --long</c>.</summary>
    internal sealed class ArchiveIndex
    {
        internal string File;
        internal bool External;
        internal string Format = "?";
        internal bool FolderSource = true;
        internal bool SemanticIndex;
        internal ulong Bytes;
        internal string Protection;
        internal string DictionaryStatus;
        internal int FileCount, FolderCount, SnapshotCount;
        internal ulong Original, Stored;
        internal readonly Dictionary<string, Item> Entries = new Dictionary<string, Item>(StringComparer.Ordinal);
        internal readonly Dictionary<string, List<Item>> Children = new Dictionary<string, List<Item>>(StringComparer.Ordinal);
        internal readonly Dictionary<string, FolderNode> Nodes = new Dictionary<string, FolderNode>(StringComparer.Ordinal);
        internal FolderNode Root;

        internal string Name { get { return System.IO.Path.GetFileName(File); } }

        internal static ArchiveIndex Parse(string file, string output, bool external = false)
        {
            var index = new ArchiveIndex { File = file, External = external };
            index.Children[""] = new List<Item>();
            index.Root = new FolderNode {
                Name = index.Name, Path = "", Icon = Shell.Icon(file, false, false), IsExpanded = true
            };
            index.Nodes[""] = index.Root;
            foreach (string line in Lines(output)) {
                string[] fields = line.Split('\t');
                if (fields[0] == "archive") {
                    foreach (string field in fields) {
                        int split = field.IndexOf('=');
                        if (split < 0)
                            continue;
                        string key = field.Substring(0, split), value = field.Substring(split + 1);
                        ulong bytes;
                        int snapshots;
                        if (key == "format") index.Format = value;
                        else if (key == "source") index.FolderSource = value != "file";
                        else if (key == "index") index.SemanticIndex = value == "yes";
                        else if (key == "bytes" && ulong.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out bytes))
                            index.Bytes = bytes;
                        else if (key == "protection") index.Protection = value;
                        else if (key == "snapshots" && int.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out snapshots))
                            index.SnapshotCount = snapshots;
                    }
                    continue;
                }
                if (fields[0] == "dictionary" && fields.Length == 3) {
                    index.DictionaryStatus = fields[2];
                    continue;
                }
                if (fields.Length != 5 || (fields[0] != "file" && fields[0] != "dir"))
                    throw new IOException(L.T("Resposta de listagem inválida."));
                bool directory = fields[0] == "dir";
                ulong size = 0, stored = 0;
                if (!directory && (!ulong.TryParse(fields[1], NumberStyles.None, CultureInfo.InvariantCulture, out size)
                    || !ulong.TryParse(fields[2], NumberStyles.None, CultureInfo.InvariantCulture, out stored)))
                    throw new IOException(L.T("Resposta de listagem inválida."));
                // The compatibility engine lists "-" where a HOLO archive gives the entry's BLAKE3.
                index.Add(fields[4], directory, size, stored, directory || fields[3] == "-" ? null : fields[3]);
            }
            foreach (List<Item> children in index.Children.Values)
                children.Sort(Compare("Name", true));
            SortNodes(index.Root);
            return index;
        }

        private void Add(string path, bool directory, ulong size, ulong stored, string hash)
        {
            int slash = path.LastIndexOf('/');
            string parent = slash < 0 ? "" : path.Substring(0, slash);
            string name = slash < 0 ? path : path.Substring(slash + 1);
            List<Item> siblings;
            if (!Children.TryGetValue(parent, out siblings))
                throw new IOException(L.F("Resposta de listagem sem a pasta {0}.", parent));
            var item = new Item {
                Name = name, Path = path, IsDirectory = directory, Size = size, Stored = stored, Hash = hash, External = External,
                Icon = Shell.Icon(name, directory, false), TypeName = Shell.TypeName(name, directory)
            };
            siblings.Add(item);
            Entries[path] = item;
            if (directory) {
                FolderCount++;
                Children[path] = new List<Item>();
                FolderNode parentNode = Nodes[parent];
                var node = new FolderNode { Name = name, Path = path, Icon = item.Icon, Parent = parentNode };
                parentNode.Children.Add(node);
                Nodes[path] = node;
            } else {
                FileCount++;
                Original += size;
                Stored += stored;
            }
            // Folders show the totals of everything below them.
            string ancestor = parent;
            while (ancestor.Length > 0) {
                Item folder = Entries[ancestor];
                if (directory) folder.Folders++;
                else {
                    folder.Files++;
                    folder.Size += size;
                    folder.Stored += stored;
                }
                int up = ancestor.LastIndexOf('/');
                ancestor = up < 0 ? "" : ancestor.Substring(0, up);
            }
        }

        private static void SortNodes(FolderNode node)
        {
            node.Children.Sort((a, b) => string.Compare(a.Name, b.Name, StringComparison.CurrentCultureIgnoreCase));
            foreach (FolderNode child in node.Children)
                SortNodes(child);
        }

        /// <summary>Files below a folder, including nested folders.</summary>
        internal IEnumerable<Item> Below(string folder)
        {
            List<Item> children;
            if (!Children.TryGetValue(folder, out children))
                yield break;
            foreach (Item child in children) {
                yield return child;
                if (child.IsDirectory)
                    foreach (Item nested in Below(child.Path))
                        yield return nested;
            }
        }

        internal static Comparison<Item> Compare(string key, bool ascending)
        {
            return (a, b) => {
                if (a.IsParent != b.IsParent)
                    return a.IsParent ? -1 : 1;
                if (a.IsDirectory != b.IsDirectory && key != "Score" && key != "Offset" && key != "Folder")
                    return a.IsDirectory ? -1 : 1;
                int order;
                switch (key) {
                    case "Size": order = a.Size.CompareTo(b.Size); break;
                    case "Stored": order = a.Stored.CompareTo(b.Stored); break;
                    case "Type": order = string.Compare(a.TypeName, b.TypeName, StringComparison.CurrentCultureIgnoreCase); break;
                    case "Folder": order = string.Compare(a.Folder, b.Folder, StringComparison.CurrentCultureIgnoreCase); break;
                    case "Offset": order = a.Offset.CompareTo(b.Offset); break;
                    case "Score": order = a.Score.CompareTo(b.Score); break;
                    default: order = 0; break;
                }
                if (order == 0)
                    order = NaturalCompare(a.Name, b.Name);
                return ascending ? order : -order;
            };
        }

        // Orders "file2" before "file10", as the Explorer does.
        internal static int NaturalCompare(string a, string b)
        {
            int i = 0, j = 0;
            while (i < a.Length && j < b.Length) {
                if (char.IsDigit(a[i]) && char.IsDigit(b[j])) {
                    int si = i, sj = j;
                    while (i < a.Length && char.IsDigit(a[i])) i++;
                    while (j < b.Length && char.IsDigit(b[j])) j++;
                    string da = a.Substring(si, i - si).TrimStart('0'), db = b.Substring(sj, j - sj).TrimStart('0');
                    if (da.Length != db.Length)
                        return da.Length.CompareTo(db.Length);
                    int digits = string.CompareOrdinal(da, db);
                    if (digits != 0)
                        return digits;
                } else {
                    int order = string.Compare(a.Substring(i, 1), b.Substring(j, 1), StringComparison.CurrentCultureIgnoreCase);
                    if (order != 0)
                        return order;
                    i++;
                    j++;
                }
            }
            return (a.Length - i).CompareTo(b.Length - j);
        }

        internal static string[] Lines(string text)
        {
            return text.Split(new[] { "\r\n", "\n" }, StringSplitOptions.RemoveEmptyEntries);
        }
    }

    /// <summary>Summary of a <c>holo verify</c> report.</summary>
    internal sealed class Health
    {
        internal string State = "Unknown";
        internal int DamagedFiles, MissingFiles, RecoveredGroups, MissingGroups;

        internal static Health Parse(string report)
        {
            var health = new Health();
            foreach (string line in ArchiveIndex.Lines(report)) {
                string[] fields = line.Split('\t');
                if (fields[0] == "archive" && fields.Length >= 2)
                    health.State = fields[1];
                else if (fields[0] == "group" && fields.Length >= 3) {
                    if (fields[2] == "Recovered") health.RecoveredGroups++;
                    else if (fields[2] == "Missing") health.MissingGroups++;
                } else if (fields[0] == "file" && fields.Length >= 2) {
                    if (fields[1] == "Missing") health.MissingFiles++;
                    else if (fields[1] == "Recovered") health.DamagedFiles++;
                }
            }
            return health;
        }
    }
}
