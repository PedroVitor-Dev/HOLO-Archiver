using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.IO;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;

namespace HoloStudio
{
    internal sealed partial class Studio
    {
        private Button create, extract, verify, heal, index, dictionary;
        private CheckBox semantic;
        private ComboBox scale;
        private string dictionaryCache;
        private bool closeRequested;
        private bool writes;

        private void WireActions()
        {
            create = Control<Button>("Create");
            extract = Control<Button>("Extract");
            verify = Control<Button>("Verify");
            heal = Control<Button>("Heal");
            index = Control<Button>("Index");
            dictionary = Control<Button>("Dictionary");
            semantic = Control<CheckBox>("Semantic");
            scale = Control<ComboBox>("Scale");
            dictionaryCache = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "HOLO Studio", "Dictionaries");

            create.Click += async (sender, args) => await PickSource();
            extract.Click += async (sender, args) => await PickExtract();
            heal.Click += async (sender, args) => await PickCopy("heal", ".reparado");
            index.Click += async (sender, args) => await PickCopy("index", ".indexado");
            verify.Click += async (sender, args) => await VerifyArchive();
            dictionary.Click += async (sender, args) => await ManageDictionary();
            scale.SelectionChanged += (sender, args) => {
                double[] sizes = { 12, 15, 18 };
                if (scale.SelectedIndex >= 0) {
                    window.FontSize = sizes[scale.SelectedIndex];
                    preview.FontSize = window.FontSize;
                }
            };
            SetBusy(false);
        }

        private void SetActionState()
        {
            create.IsEnabled = dictionary.IsEnabled = !busy;
            semantic.IsEnabled = verify.IsEnabled = heal.IsEnabled = index.IsEnabled = !busy && archive != null;
            var selected = SelectedRow();
            extract.IsEnabled = !busy && archive != null && selected != null && !selected.Directory;
            cancel.IsEnabled = busy && !writes;
        }

        private string SavePath(string file, string filter)
        {
            var dialog = new SaveFileDialog { FileName = file, Filter = filter, OverwritePrompt = false };
            return dialog.ShowDialog(window) == true ? dialog.FileName : null;
        }

        private async Task PickSource()
        {
            string input = null;
            var choice = MessageBox.Show(window, "Deseja compactar uma pasta? Escolha Não para um arquivo.",
                "Criar arquivo HOLO", MessageBoxButton.YesNoCancel, MessageBoxImage.Question);
            if (choice == MessageBoxResult.Yes) {
                using (var picker = new System.Windows.Forms.FolderBrowserDialog()) {
                    if (picker.ShowDialog() == System.Windows.Forms.DialogResult.OK)
                        input = picker.SelectedPath;
                }
            } else if (choice == MessageBoxResult.No) {
                var picker = new OpenFileDialog { CheckFileExists = true };
                if (picker.ShowDialog(window) == true)
                    input = picker.FileName;
            }
            if (input == null)
                return;
            string output = SavePath(Path.GetFileName(input.TrimEnd(Path.DirectorySeparatorChar)) + ".holo",
                "Arquivos HOLO (*.holo)|*.holo");
            if (output == null)
                return;
            var profile = MessageBox.Show(window,
                "Sim: automático, tenta reduzir registros estruturados.\nNão: rápido, pula a análise estrutural.\nAmbos usam proteção RaptorQ padrão.",
                "Perfil de compactação", MessageBoxButton.YesNoCancel, MessageBoxImage.Question);
            if (profile == MessageBoxResult.Cancel)
                return;
            bool useDictionary = false;
            string package = null;
            if (Directory.Exists(dictionaryCache) && Directory.GetFiles(dictionaryCache, "*.hdict").Length > 0 &&
                MessageBox.Show(window, "Usar um dicionário local?", "Compactação", MessageBoxButton.YesNo) == MessageBoxResult.Yes) {
                var picker = new OpenFileDialog { Filter = "Dicionários HOLO (*.hdict)|*.hdict", InitialDirectory = dictionaryCache };
                if (picker.ShowDialog(window) != true)
                    return;
                useDictionary = true;
                package = picker.FileName;
            }
            await PackArchive(input, output, profile == MessageBoxResult.Yes, useDictionary ? package : null);
        }

        private async Task PackArchive(string input, string output, bool structured, string package)
        {
            bool written = await Operate("Compactando…", async () => {
                await CheckProtocol();
                string result = await WriteOutput(output, staging => {
                    var args = new List<string> { "pack", input, staging };
                    if (!structured) args.Add("--no-structured");
                    if (package != null) { args.Add("--dict"); args.Add(package); }
                    return args.ToArray();
                });
                preview.Text = result;
                status.Text = "Arquivo criado.";
            });
            if (written && !closeRequested) {
                string result = preview.Text;
                await OpenArchive(output);
                previewTitle.Text = "Resultado da compactação";
                preview.Text = result;
            }
        }

        private async Task PickExtract()
        {
            var row = SelectedRow();
            if (row == null || row.Directory)
                return;
            string output = SavePath(Path.GetFileName(row.Path), "Todos os arquivos (*.*)|*.*");
            if (output != null)
                await ExtractEntry(row, output);
        }

        private Task<bool> ExtractEntry(Row row, string output)
        {
            return Operate("Recuperando entrada…", async () => {
                await WriteOutput(output, staging => WithCache("extract", archive, row.Path, staging));
                status.Text = "Entrada recuperada.";
            });
        }

        private async Task PickCopy(string operation, string suffix)
        {
            string output = SavePath(Path.GetFileNameWithoutExtension(archive) + suffix + ".holo",
                "Arquivos HOLO (*.holo)|*.holo");
            if (output != null)
                await MakeCopy(operation, output);
        }

        private Task<bool> MakeCopy(string operation, string output)
        {
            return Operate(operation == "heal" ? "Reparando…": "Gerando índice…", async () => {
                string result = await WriteOutput(output, staging => WithCache(operation, archive, staging));
                previewTitle.Text = operation == "heal" ? "Reparo" : "Índice semântico";
                preview.Text = result.Trim();
                status.Text = "Cópia gravada.";
            });
        }

        private Task<bool> VerifyArchive()
        {
            return Operate("Verificando integridade…", async () => {
                var reply = await engine.Run(WithCache("verify", archive));
                previewTitle.Text = "Diagnóstico de integridade";
                preview.Text = reply.Output + reply.Error;
                status.Text = reply.ExitCode == 0 ? "Verificação concluída." : "Foram encontrados problemas.";
            });
        }

        private async Task ManageDictionary()
        {
            var action = MessageBox.Show(window, "Sim: importar um .hdict. Não: inspecionar um dicionário.",
                "Dicionários", MessageBoxButton.YesNoCancel, MessageBoxImage.Question);
            if (action == MessageBoxResult.Cancel)
                return;
            var picker = new OpenFileDialog { Filter = "Dicionários HOLO (*.hdict)|*.hdict", InitialDirectory = dictionaryCache };
            if (picker.ShowDialog(window) != true)
                return;
            await Operate("Verificando dicionário…", async () => {
                await CheckProtocol();
                string result = await engine.Read("dict", "inspect", picker.FileName);
                if (action == MessageBoxResult.Yes) {
                    writes = true;
                    SetActionState();
                    Directory.CreateDirectory(dictionaryCache);
                    await engine.Read("dict", "import", picker.FileName, dictionaryCache);
                }
                previewTitle.Text = "Dicionário";
                preview.Text = result;
                status.Text = action == MessageBoxResult.Yes ? "Dicionário importado." : "Dicionário verificado.";
            });
        }

        private async Task CheckProtocol()
        {
            if (protocolChecked)
                return;
            if ((await engine.Read("studio-protocol")).Trim() != "1")
                throw new IOException("Versão do motor incompatível com o Studio.");
            protocolChecked = true;
        }

        private string[] WithCache(params string[] args)
        {
            var result = new List<string>(args);
            result.Add("--dict-dir");
            result.Add(dictionaryCache);
            return result.ToArray();
        }

        private Task<bool> RunExplorerAction(string source, bool pack)
        {
            return Operate(pack ? "Compactando pelo Explorador…" : "Extraindo pelo Explorador…", async () => {
                await CheckProtocol();
                string input = Path.GetFullPath(source);
                if (input.Equals(Path.GetPathRoot(input), StringComparison.OrdinalIgnoreCase))
                    throw new IOException("Selecione um arquivo ou uma pasta fora da raiz da unidade.");
                string destination = pack
                    ? input.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar) + ".holo"
                    : Path.Combine(Path.GetDirectoryName(input), Path.GetFileNameWithoutExtension(input) + ".extraido");
                if (!pack && !string.Equals(Path.GetExtension(input), ".holo", StringComparison.OrdinalIgnoreCase))
                    throw new IOException("Selecione um arquivo .holo para extrair.");
                await WriteOutput(destination, staging => pack
                    ? new[] { "pack", input, staging }
                    : WithCache("unpack-dir", input, staging), !pack);
            });
        }
        private async Task<string> WriteOutput(string destination, Func<string, string[]> args, bool folder = false)
        {
            if (File.Exists(destination) || Directory.Exists(destination))
                throw new IOException("O destino já existe. Escolha um nome novo.");
            string directory = Path.Combine(Path.GetDirectoryName(destination), ".holo-studio-" + Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(directory);
            string staging = Path.Combine(directory, "output");
            try {
                string result = await engine.Read(args(staging));
                if (folder) Directory.Move(staging, destination);
                else File.Move(staging, destination);
                return result;
            }
            finally { Directory.Delete(directory, true); }
        }

    }
}
