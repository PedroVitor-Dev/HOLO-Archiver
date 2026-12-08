using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using Shapes = System.Windows.Shapes;

namespace HoloStudio
{
    internal enum PromptKind { Info, Question, Warning, Error, Success, Brand }

    /// <summary>Themed replacement for MessageBox with up to three buttons.</summary>
    internal static class Prompt
    {
        /// <summary>Keeps the end of a long path in view, where the file or folder name is.</summary>
        internal static void ShowEnd(TextBox box)
        {
            if (box.IsKeyboardFocused)
                return;
            box.CaretIndex = box.Text.Length;
            box.ScrollToHorizontalOffset(double.MaxValue);
        }

        /// <summary>Returns the index of the chosen button, or -1 when the window is closed.</summary>
        internal static int Show(Window owner, PromptKind kind, string heading, string message, string details,
            params string[] buttons)
        {
            Window dialog = Theme.LoadWindow("PromptDialog.xaml");
            if (owner != null && owner.IsVisible)
                dialog.Owner = owner;
            else
                dialog.WindowStartupLocation = WindowStartupLocation.CenterScreen;
            dialog.Title = heading;
            Find<TextBlock>(dialog, "Heading").Text = heading;
            var text = Find<TextBlock>(dialog, "Message");
            text.Text = message ?? "";
            text.Visibility = string.IsNullOrEmpty(message) ? Visibility.Collapsed : Visibility.Visible;
            if (!string.IsNullOrEmpty(details)) {
                var box = Find<TextBox>(dialog, "Details");
                box.Text = details;
                box.Visibility = Visibility.Visible;
            }
            Decorate(dialog, kind);
            int choice = -1;
            var panel = Find<StackPanel>(dialog, "Buttons");
            for (int i = 0; i < buttons.Length; i++) {
                int index = i;
                var button = new Button { Content = buttons[i], Margin = new Thickness(i == 0 ? 0 : 8, 0, 0, 0) };
                if (i == 0) {
                    button.Style = (Style)Theme.Resource("Primary");
                    button.IsDefault = true;
                }
                if (i == buttons.Length - 1 && buttons.Length > 1)
                    button.IsCancel = true;
                button.Click += (sender, args) => { choice = index; dialog.Close(); };
                panel.Children.Add(button);
            }
            if (buttons.Length == 1)
                ((Button)panel.Children[0]).IsCancel = true;
            dialog.ShowDialog();
            return choice;
        }

        internal static void Error(Window owner, string heading, string message)
        {
            Show(owner, PromptKind.Error, heading, message, null, "OK");
        }

        private static void Decorate(Window dialog, PromptKind kind)
        {
            var tile = Find<Border>(dialog, "Tile");
            var shape = Find<Shapes.Path>(dialog, "GlyphShape");
            var mark = Find<Shapes.Path>(dialog, "GlyphMark");
            string line = "G.Circle", accent = "G.InfoMark", tone = null, soft = null;
            switch (kind) {
                case PromptKind.Question: line = "G.Circle"; accent = "G.InfoMark"; break;
                case PromptKind.Warning: line = "G.Triangle"; accent = "G.Exclaim"; tone = "B.Warning"; soft = "B.WarningSoft"; break;
                case PromptKind.Error: line = "G.Circle"; accent = "G.Cross"; tone = "B.Danger"; soft = "B.DangerSoft"; break;
                case PromptKind.Success: line = "G.Circle"; accent = "G.Check"; tone = "B.Success"; soft = "B.SuccessSoft"; break;
                case PromptKind.Brand:
                    Find<Viewbox>(dialog, "GlyphBox").Visibility = Visibility.Collapsed;
                    Find<Image>(dialog, "LogoImage").Visibility = Visibility.Visible;
                    tile.Background = Brushes.Transparent;
                    return;
            }
            shape.Data = (Geometry)Theme.Resource(line);
            mark.Data = (Geometry)Theme.Resource(accent);
            if (tone != null) {
                shape.SetResourceReference(Shapes.Shape.StrokeProperty, tone);
                mark.SetResourceReference(Shapes.Shape.StrokeProperty, tone);
                tile.SetResourceReference(Border.BackgroundProperty, soft);
            }
        }

        internal static T Find<T>(Window window, string name) where T : class
        {
            return (T)window.FindName(name);
        }
    }

    internal sealed class CompressRequest
    {
        internal string Source;
        internal List<string> Sources;
        internal string Target;
        internal bool Structured = true;
        internal string Dictionary;
        /// "normal", "high" or "none"; null writes format 0.5.
        internal string Protection = "normal";

        internal string[] Arguments(string staging)
        {
            var args = new List<string>();
            if (Sources != null && Sources.Count > 1) {
                args.Add("pack-items");
                args.Add(staging);
                args.AddRange(Sources);
            } else {
                args.AddRange(new[] { "pack", Source, staging });
            }
            if (!Structured) args.Add("--no-structured");
            if (Dictionary != null) args.AddRange(new[] { "--dict", Dictionary });
            if (Protection == null) args.AddRange(new[] { "--format", "0.5" });
            else args.AddRange(new[] { "--protection", Protection });
            return args.ToArray();
        }
    }

    internal static class CompressDialog
    {
        internal static CompressRequest Show(Window owner, string source, List<string> selection = null, string suggestedTarget = null)
        {
            Window dialog = Theme.LoadWindow("CompressDialog.xaml");
            if (owner != null) dialog.Owner = owner;
            else {
                dialog.WindowStartupLocation = WindowStartupLocation.CenterScreen;
                dialog.ShowInTaskbar = true;
            }
            var sourceBox = Prompt.Find<TextBox>(dialog, "Source");
            var target = Prompt.Find<TextBox>(dialog, "Target");
            var useDictionary = Prompt.Find<CheckBox>(dialog, "UseDictionary");
            var dictionaryRow = Prompt.Find<DockPanel>(dialog, "DictionaryRow");
            var dictionary = Prompt.Find<TextBox>(dialog, "Dictionary");
            var error = Prompt.Find<TextBlock>(dialog, "Error");
            bool targetEdited = false;
            CompressRequest request = null;

            Action suggest = () => {
                string path = sourceBox.Text.Trim().Trim('"');
                if (targetEdited || path.Length == 0 || !Files.Exists(path))
                    return;
                string parent = Path.GetDirectoryName(path.TrimEnd('\\', '/'));
                if (string.IsNullOrEmpty(parent))
                    return;
                target.Text = Files.Unique(parent, Files.ArchiveStem(path) + ".holo", true);
                targetEdited = false;
            };
            var advice = Prompt.Find<TextBlock>(dialog, "Advice");
            string normalAdvice = advice.Text;
            sourceBox.TextChanged += (sender, args) => {
                suggest();
                Prompt.ShowEnd(sourceBox);
                advice.Text = Compressed(sourceBox.Text.Trim().Trim('"'))
                    ? L.T("Este conteúdo já vem comprimido (vídeo, foto, áudio ou pacote). O .holo terá quase o tamanho original, mais a proteção escolhida.")
                    : normalAdvice;
            };
            var legacy = Prompt.Find<CheckBox>(dialog, "Legacy");
            RoutedEventHandler format = (sender, args) =>
                Prompt.Find<StackPanel>(dialog, "ProtectionPanel").IsEnabled = legacy.IsChecked != true;
            legacy.Checked += format;
            legacy.Unchecked += format;
            target.TextChanged += (sender, args) => {
                if (target.IsKeyboardFocused) targetEdited = true;
                else Prompt.ShowEnd(target);
            };
            if (selection != null) {
                sourceBox.IsReadOnly = true;
                Prompt.Find<Button>(dialog, "PickFile").IsEnabled = false;
                Prompt.Find<Button>(dialog, "PickFolder").IsEnabled = false;
                sourceBox.Text = selection.Count == 1 ? source : Format.Count(selection.Count, "item selecionado", "itens selecionados");
                sourceBox.ToolTip = string.Join(Environment.NewLine, selection);
                target.Text = suggestedTarget;
            } else if (source != null) {
                sourceBox.Text = source;
            }

            bool hasDictionaries = Directory.Exists(Paths.Dictionaries)
                && Directory.GetFiles(Paths.Dictionaries, "*.hdict").Length > 0;
            Action refresh = () => {
                dictionaryRow.IsEnabled = useDictionary.IsChecked == true;
            };
            useDictionary.Checked += (sender, args) => refresh();
            useDictionary.Unchecked += (sender, args) => refresh();
            useDictionary.ToolTip = hasDictionaries ? null : L.T("Importe um dicionário em Ferramentas > Dicionários para usá-lo aqui.");
            refresh();

            Prompt.Find<Button>(dialog, "PickFile").Click += (sender, args) => {
                var picker = new OpenFileDialog { CheckFileExists = true, Title = L.T("Escolha o arquivo para compactar") };
                if (picker.ShowDialog(dialog) == true)
                    sourceBox.Text = picker.FileName;
            };
            Prompt.Find<Button>(dialog, "PickFolder").Click += (sender, args) => {
                string folder = Shell.PickFolder(dialog, L.T("Escolha a pasta para compactar"), sourceBox.Text);
                if (folder != null)
                    sourceBox.Text = folder;
            };
            Prompt.Find<Button>(dialog, "PickTarget").Click += (sender, args) => {
                var picker = new SaveFileDialog {
                    Filter = L.T("Arquivos HOLO") + " (*.holo)|*.holo", OverwritePrompt = false, AddExtension = true, DefaultExt = ".holo",
                    FileName = Path.GetFileName(target.Text), Title = L.T("Salvar arquivo HOLO como")
                };
                string folder = Path.GetDirectoryName(target.Text);
                if (!string.IsNullOrEmpty(folder) && Directory.Exists(folder))
                    picker.InitialDirectory = folder;
                if (picker.ShowDialog(dialog) == true) {
                    target.Text = picker.FileName;
                    targetEdited = true;
                }
            };
            Prompt.Find<Button>(dialog, "PickDictionary").Click += (sender, args) => {
                var picker = new OpenFileDialog { Filter = L.T("Dicionários HOLO") + " (*.hdict)|*.hdict", Title = L.T("Escolha um dicionário") };
                if (Directory.Exists(Paths.Dictionaries))
                    picker.InitialDirectory = Paths.Dictionaries;
                if (picker.ShowDialog(dialog) == true) {
                    dictionary.Text = picker.FileName;
                    useDictionary.IsChecked = true;
                }
            };
            Prompt.Find<Button>(dialog, "Ok").Click += (sender, args) => {
                string input = selection == null ? sourceBox.Text.Trim().Trim('"') : selection[0];
                string output = target.Text.Trim().Trim('"');
                string problem;
                try {
                    problem = CheckPaths(input, ref output, useDictionary.IsChecked == true ? dictionary.Text : null);
                    if (problem == null && selection != null) {
                        foreach (string item in selection) {
                            if (!Files.Exists(item)) {
                                problem = L.F("O item não existe mais: {0}", item);
                                break;
                            }
                            if (Directory.Exists(item) && output.StartsWith(item.TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase)) {
                                problem = L.T("Salve o .holo fora das pastas selecionadas.");
                                break;
                            }
                        }
                    }
                } catch (ArgumentException) { problem = L.T("Um dos caminhos é inválido."); }
                catch (NotSupportedException) { problem = L.T("Um dos caminhos é inválido."); }
                catch (PathTooLongException) { problem = L.T("Um dos caminhos é longo demais."); }
                if (problem != null) {
                    error.Text = problem;
                    error.Visibility = Visibility.Visible;
                    return;
                }
                string protection = Prompt.Find<CheckBox>(dialog, "Legacy").IsChecked == true ? null
                    : Prompt.Find<RadioButton>(dialog, "ProtectionHigh").IsChecked == true ? "high"
                    : Prompt.Find<RadioButton>(dialog, "ProtectionChameleon").IsChecked == true ? "chameleon"
                    : Prompt.Find<RadioButton>(dialog, "ProtectionNone").IsChecked == true ? "none" : "normal";
                request = new CompressRequest {
                    Source = Path.GetFullPath(input), Sources = selection, Target = output,
                    Structured = Prompt.Find<RadioButton>(dialog, "ProfileAuto").IsChecked == true,
                    Dictionary = useDictionary.IsChecked == true ? dictionary.Text : null,
                    Protection = protection
                };
                dialog.Close();
            };
            dialog.Loaded += (sender, args) => {
                Prompt.ShowEnd(sourceBox);
                Prompt.ShowEnd(target);
                if (source == null) sourceBox.Focus();
                else Prompt.Find<Button>(dialog, "Ok").Focus();
            };
            dialog.ShowDialog();
            return request;
        }

        private static readonly string[] Packed = { ".mp4", ".m4v", ".mov", ".mkv", ".avi", ".wmv", ".webm", ".mp3", ".m4a", ".aac",
            ".ogg", ".opus", ".flac", ".jpg", ".jpeg", ".png", ".gif", ".webp", ".heic", ".zip", ".rar", ".7z", ".gz", ".xz", ".bz2",
            ".zst", ".holo", ".docx", ".xlsx", ".pptx", ".pdf", ".epub" };

        /// <summary>Whether a file, or most bytes of a folder, already use their own compression.</summary>
        private static bool Compressed(string path)
        {
            try {
                if (File.Exists(path))
                    return Array.IndexOf(Packed, Path.GetExtension(path).ToLowerInvariant()) >= 0;
                if (!Directory.Exists(path))
                    return false;
                long packed = 0, total = 0;
                int seen = 0;
                foreach (string file in Directory.EnumerateFiles(path, "*", SearchOption.AllDirectories)) {
                    if (++seen > 2000)
                        break;
                    long length = new FileInfo(file).Length;
                    total += length;
                    if (Array.IndexOf(Packed, Path.GetExtension(file).ToLowerInvariant()) >= 0)
                        packed += length;
                }
                return total > 0 && packed * 10 >= total * 8;
            } catch (IOException) { return false; }
            catch (UnauthorizedAccessException) { return false; }
            catch (ArgumentException) { return false; }
        }

        /// <summary>Returns the first problem with the chosen paths, or null, and completes the archive name.</summary>
        private static string CheckPaths(string input, ref string output, string dictionary)
        {
            if (input.Length == 0 || !Files.Exists(input))
                return L.T("Escolha um arquivo ou uma pasta existente.");
            string full = Path.GetFullPath(input);
            if (string.Equals(Path.GetPathRoot(full), full, StringComparison.OrdinalIgnoreCase))
                return L.T("Escolha uma pasta dentro da unidade, não a raiz.");
            if (output.Length == 0)
                return L.T("Informe o arquivo .holo de destino.");
            if (!output.EndsWith(".holo", StringComparison.OrdinalIgnoreCase))
                output += ".holo";
            output = Path.GetFullPath(output);
            if (Files.Exists(output))
                return L.T("Já existe um arquivo com esse nome. Escolha outro nome.");
            string parent = Path.GetDirectoryName(output);
            if (string.IsNullOrEmpty(parent) || !Directory.Exists(parent))
                return L.T("A pasta de destino não existe.");
            if (Directory.Exists(full) && output.StartsWith(full.TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase))
                return L.T("Salve o .holo fora da pasta que será compactada.");
            if (dictionary != null && !File.Exists(dictionary))
                return L.T("Escolha um dicionário .hdict ou desmarque a opção.");
            return null;
        }
    }

    internal sealed class ExtractRequest
    {
        internal string Destination;
        internal bool Selection;
        internal bool OpenWhenDone;
    }

    internal static class ExtractDialog
    {
        internal static ExtractRequest Show(Window owner, string archive, int selected, string selectionLabel)
        {
            Window dialog = Theme.LoadWindow("ExtractDialog.xaml");
            dialog.Owner = owner;
            var target = Prompt.Find<TextBox>(dialog, "Target");
            var error = Prompt.Find<TextBlock>(dialog, "Error");
            var scopeSelection = Prompt.Find<RadioButton>(dialog, "ScopeSelection");
            Prompt.Find<TextBlock>(dialog, "Subtitle").Text = Path.GetFileName(archive);
            target.Text = Path.Combine(Path.GetDirectoryName(archive), Files.FolderStem(archive));
            if (selected > 0) {
                scopeSelection.Content = L.F("Somente a _seleção: {0}", selectionLabel);
                scopeSelection.IsChecked = true;
            } else {
                scopeSelection.Content = L.T("Somente a _seleção (nenhum item selecionado)");
                scopeSelection.IsEnabled = false;
            }
            ExtractRequest request = null;
            Prompt.Find<Button>(dialog, "PickTarget").Click += (sender, args) => {
                string folder = Shell.PickFolder(dialog, L.T("Escolha a pasta de destino"), target.Text);
                if (folder != null)
                    target.Text = folder;
            };
            Prompt.Find<Button>(dialog, "Ok").Click += (sender, args) => {
                string path = target.Text.Trim().Trim('"');
                string problem = null;
                try {
                    if (path.Length == 0 || !Path.IsPathRooted(path))
                        problem = L.T("Informe o caminho completo da pasta de destino.");
                    else if (File.Exists(path))
                        problem = L.T("O destino é um arquivo. Escolha uma pasta.");
                    else
                        path = Path.GetFullPath(path);
                } catch (ArgumentException) { problem = L.T("O caminho de destino é inválido."); }
                catch (NotSupportedException) { problem = L.T("O caminho de destino é inválido."); }
                catch (PathTooLongException) { problem = L.T("O caminho de destino é longo demais."); }
                if (problem != null) {
                    error.Text = problem;
                    error.Visibility = Visibility.Visible;
                    return;
                }
                request = new ExtractRequest {
                    Destination = path, Selection = scopeSelection.IsChecked == true,
                    OpenWhenDone = Prompt.Find<CheckBox>(dialog, "OpenWhenDone").IsChecked == true
                };
                dialog.Close();
            };
            target.TextChanged += (sender, args) => Prompt.ShowEnd(target);
            dialog.Loaded += (sender, args) => {
                Prompt.ShowEnd(target);
                Prompt.Find<Button>(dialog, "Ok").Focus();
            };
            dialog.ShowDialog();
            return request;
        }
    }
}
