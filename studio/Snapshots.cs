using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

namespace HoloStudio
{
    internal sealed partial class Studio
    {
        private bool CanAddSnapshot
        {
            get {
                return Archive != null && !Archive.External && !Archive.SemanticIndex
                    && (Archive.Format == "0.7" || Archive.Format == "0.8");
            }
        }

        internal async Task PickSnapshotFolder()
        {
            if (busy || Archive == null)
                return;
            if (!CanAddSnapshot) {
                Prompt.Show(Window, PromptKind.Info, "Adicionar snapshot",
                    "Use um arquivo HOLO 0.7 ou 0.8 sem índice semântico.", Archive.Name, "Fechar");
                return;
            }
            string path = Shell.PickFolder(Window, "Escolha a pasta atualizada", Path.GetDirectoryName(Archive.File));
            if (path != null)
                await OfferSnapshot(path, false);
        }

        internal async Task OfferSnapshot(string folder, bool fromDrop)
        {
            if (busy || Archive == null)
                return;
            if (!CanAddSnapshot || !Directory.Exists(folder)) {
                Prompt.Show(Window, PromptKind.Info, "Adicionar snapshot",
                    "Escolha uma pasta existente e um arquivo HOLO 0.7 ou 0.8 sem índice semântico.", Archive.Name, "Fechar");
                return;
            }
            int choice = Prompt.Show(Window, PromptKind.Question, "Adicionar snapshot",
                "A pasta atualizada vira uma nova versão dentro de " + Archive.Name + ". As versões anteriores ficam no histórico.",
                folder, fromDrop ? new[] { "Adicionar Snapshot", "Compactar separado…", "Cancelar" }
                    : new[] { "Adicionar Snapshot", "Cancelar" });
            if (fromDrop && choice == 1)
                await Compress(folder);
            if (choice == 0)
                await AddSnapshot(folder);
        }

        internal async Task<bool> AddSnapshot(string folder)
        {
            if (busy || !CanAddSnapshot)
                return false;
            string archive = Archive.File;
            string result = null;
            bool committed = await Operate("Gravando snapshot…", async () => {
                writes = true;
                SetActionState();
                result = await engine.Read(Paths.Reader("snapshot", "add", archive, folder));
            });
            if (!committed || closeRequested || !await OpenArchive(archive))
                return false;
            string[] fields = result.Trim().Split('\t');
            ulong growth;
            if (fields.Length == 3 && fields[0] == "snapshot" &&
                ulong.TryParse(fields[2], NumberStyles.None, CultureInfo.InvariantCulture, out growth))
                SetStatus("Snapshot " + fields[1] + " salvo. Crescimento de " + Format.Bytes(growth) + ".", Tone.Success);
            return true;
        }

        internal async Task ShowSnapshots()
        {
            var history = await ReadSnapshots();
            if (history == null)
                return;
            if (history.Count == 0) {
                Prompt.Show(Window, PromptKind.Info, "Histórico de snapshots",
                    "Adicione uma pasta atualizada para guardar a primeira versão do histórico.", Archive.Name, "Fechar");
                return;
            }
            var dialog = Theme.LoadWindow("SnapshotsDialog.xaml");
            dialog.Owner = Window;
            Prompt.Find<TextBlock>(dialog, "ArchiveName").Text = Archive.Name;
            var rows = Prompt.Find<ListView>(dialog, "Snapshots");
            var button = Prompt.Find<Button>(dialog, "Restore");
            SnapshotItem selected = null;
            rows.ItemsSource = history;
            rows.SelectionChanged += (sender, args) => button.IsEnabled = rows.SelectedItem != null;
            button.Click += (sender, args) => {
                selected = rows.SelectedItem as SnapshotItem;
                dialog.Close();
            };
            rows.SelectedIndex = 0;
            dialog.ShowDialog();
            if (selected == null)
                return;

            string parent = Shell.PickFolder(Window, "Escolha onde criar a pasta restaurada", Path.GetDirectoryName(Archive.File));
            if (parent == null)
                return;
            string target = Files.Unique(parent, Files.FolderStem(Archive.File) + " - snapshot " + selected.Id, false);
            if (await RestoreSnapshot(selected.Id, target) && !Unattended)
                Shell.OpenFolder(target);
        }

        internal async Task<List<SnapshotItem>> ReadSnapshots()
        {
            if (busy || Archive == null || Archive.External)
                return null;
            var items = new List<SnapshotItem>();
            bool read = await Operate("Lendo o histórico de snapshots…", async () => {
                string output = await engine.Read(Paths.Reader("snapshot", "list", Archive.File));
                foreach (string line in ArchiveIndex.Lines(output)) {
                    string[] fields = line.Split('\t');
                    int id;
                    long timestamp = 0;
                    if (fields.Length != 3 || fields[0] != "snapshot"
                        || !int.TryParse(fields[1], NumberStyles.None, CultureInfo.InvariantCulture, out id)
                        || id != items.Count + 1
                        || (fields[2] != "-" && !long.TryParse(fields[2], NumberStyles.None, CultureInfo.InvariantCulture, out timestamp)))
                        throw new IOException("Histórico de snapshots inválido.");
                    items.Add(new SnapshotItem {
                        Id = id,
                        Name = id == 1 ? "Versão inicial" : "Snapshot " + id,
                        Date = fields[2] == "-" ? "Antes da primeira captura"
                            : DateTimeOffset.FromUnixTimeSeconds(timestamp).ToLocalTime().ToString("dd/MM/yyyy HH:mm:ss", Format.Culture)
                    });
                }
            });
            items.Reverse();
            return read ? items : null;
        }

        internal Task<bool> RestoreSnapshot(int id, string target)
        {
            if (busy || Archive == null || Archive.External)
                return Task.FromResult(false);
            return Operate("Restaurando snapshot " + id + "…", async () => {
                await Files.WriteNew(engine, target, staging => Paths.Reader("snapshot", "restore", Archive.File,
                    id.ToString(CultureInfo.InvariantCulture), staging), true);
                SetStatus("Snapshot " + id + " restaurado em " + target + ".", Tone.Success);
            });
        }
    }

    public sealed class SnapshotItem
    {
        internal int Id;
        public string Name { get; set; }
        public string Date { get; set; }
    }
}
