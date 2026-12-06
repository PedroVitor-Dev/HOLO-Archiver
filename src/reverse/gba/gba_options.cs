using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace HoloStudio
{
    internal sealed class GbaOption
    {
        internal readonly string Id;
        internal GbaOption(string id, string text) { Id = id; Text = text; }
        public string Text { get; private set; }
    }

    internal sealed class GbaOptions
    {
        private static readonly GbaOption[] ControllerModes = {
            new GbaOption("auto", "Automático · primeiro controle"),
            new GbaOption("keyboard", "Somente teclado"),
        };
        private static readonly GbaOption[] Layouts = {
            new GbaOption("gba", "GBA / Nintendo · A à direita"),
            new GbaOption("western", "Xbox / PlayStation · A embaixo"),
        };
        private static readonly GbaOption[] Limits = {
            new GbaOption("0", "Cadência do jogo"),
            new GbaOption("30", "30 FPS"), new GbaOption("45", "45 FPS"), new GbaOption("60", "60 FPS"),
        };
        private static readonly GbaOption[] Images = {
            new GbaOption("original", "Cores originais (padrão)"),
            new GbaOption("lcd", "Simulação do LCD do GBA"),
        };

        internal string Controller = "auto", Layout = "gba", Limit = "0", Image = "original";
        internal bool Vsync = true;

        private static bool DeviceKey(string value) { return Regex.IsMatch(value, @"\A[0-9a-f]{64}\z"); }

        internal static GbaOptions Load(string path, string legacyPath)
        {
            var result = new GbaOptions();
            try {
                if (!File.Exists(path)) path = legacyPath;
                if (!File.Exists(path) || new FileInfo(path).Length > 4096) return result;
                string[] lines = File.ReadAllLines(path, Encoding.UTF8);
                if (lines.Length != 4 && lines.Length != 5) return result;
                if (ControllerModes.Any(choice => choice.Id == lines[0]) || DeviceKey(lines[0]))
                    result.Controller = lines[0];
                if (Layouts.Any(choice => choice.Id == lines[1])) result.Layout = lines[1];
                if (Limits.Any(choice => choice.Id == lines[2])) result.Limit = lines[2];
                result.Vsync = lines[3] != "off";
                if (lines.Length == 5 && Images.Any(choice => choice.Id == lines[4])) result.Image = lines[4];
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            return result;
        }

        internal void Save(string path)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            string temporary = path + "." + Guid.NewGuid().ToString("N");
            try {
                File.WriteAllLines(temporary, new[] { Controller, Layout, Limit, Vsync ? "on" : "off", Image }, Encoding.UTF8);
                if (File.Exists(path)) File.Replace(temporary, path, null);
                else File.Move(temporary, path);
            }
            finally { File.Delete(temporary); }
        }

        internal static List<GbaOption> Detected(string output)
        {
            var options = new List<GbaOption>();
            using (var lines = new StringReader(output)) {
                string line;
                while ((line = lines.ReadLine()) != null) {
                    string[] fields = line.Split(new[] { '\t' }, 3);
                    if (fields.Length == 3 && fields[0] == "gamepad" && DeviceKey(fields[1]) &&
                        !options.Any(option => option.Id == fields[1]))
                        options.Add(new GbaOption(fields[1], fields[2]));
                }
            }
            return options;
        }

        internal GbaOptions Show(Window owner, IList<GbaOption> detected)
        {
            var inputs = new List<GbaOption>(ControllerModes);
            if (detected != null) inputs.AddRange(detected);
            if (!inputs.Any(choice => choice.Id == Controller))
                inputs.Add(new GbaOption(Controller, "Controle preferido · desconectado"));

            var input = Choice(inputs, Controller);
            var layout = Choice(Layouts, Layout);
            var limit = Choice(Limits, Limit);
            var image = Choice(Images, Image);
            var vsync = new CheckBox {
                Content = "Sincronizar com o monitor (VSync)", IsChecked = Vsync,
                Foreground = GbaMenuLook.Brush("#EDF4FA"), Margin = new Thickness(0, 17, 0, 0)
            };
            var window = new Window {
                Owner = owner, Title = "Configurações do jogo", Width = 680, MinWidth = 620,
                SizeToContent = SizeToContent.Height, WindowStartupLocation = WindowStartupLocation.CenterOwner,
                ShowInTaskbar = false, Background = GbaMenuLook.Brush("#101826"), ResizeMode = ResizeMode.NoResize
            };
            var content = new StackPanel { Margin = new Thickness(20) };
            var columns = new Grid { Margin = new Thickness(0, 0, 0, 14) };
            columns.ColumnDefinitions.Add(new ColumnDefinition());
            columns.ColumnDefinitions.Add(new ColumnDefinition());
            var controls = new StackPanel();
            controls.Children.Add(GbaMenuLook.Text("Controles", 17, "#EDF4FA", FontWeights.SemiBold));
            AddField(controls, "Dispositivo", input);
            AddField(controls, "Padrão dos botões", layout);
            string held = detected == null ? "Detecção indisponível. O teclado continua disponível."
                : detected.Count == 0 ? "Nenhum controle detectado. O modo automático aceita conexões durante o jogo." : "";
            if (held.Length != 0) AddNote(controls, held);
            AddNote(controls, "Teclado · setas, Z/X (A/B), A/S (L/R), Enter (Start), Shift direito (Select), Esc (menu).");
            columns.Children.Add(Card(controls, 0));
            var video = new StackPanel();
            video.Children.Add(GbaMenuLook.Text("Vídeo", 17, "#EDF4FA", FontWeights.SemiBold));
            AddField(video, "Imagem", image);
            AddField(video, "Limite de FPS", limit);
            video.Children.Add(vsync);
            AddNote(video, "O limite atua na imagem. O jogo e o áudio seguem na cadência do GBA.");
            columns.Children.Add(Card(video, 1));
            content.Children.Add(columns);

            var actions = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right };
            var cancel = GbaMenuLook.Action("Cancelar", false);
            cancel.Width = 100;
            cancel.IsCancel = true;
            actions.Children.Add(cancel);
            var apply = GbaMenuLook.Action("Salvar", true);
            apply.Background = GbaMenuLook.Brush("#6BE7BC");
            apply.Width = 108;
            apply.Margin = new Thickness(8, 0, 0, 0);
            apply.IsDefault = true;
            apply.Click += (sender, e) => window.DialogResult = true;
            actions.Children.Add(apply);
            content.Children.Add(actions);
            window.Content = content;
            if (window.ShowDialog() != true) return null;
            return new GbaOptions { Controller = Pick(input), Layout = Pick(layout), Limit = Pick(limit),
                Image = Pick(image), Vsync = vsync.IsChecked == true };
        }

        private static ComboBox Choice(IEnumerable<GbaOption> options, string value)
        {
            var entries = options.ToList();
            return new ComboBox { ItemsSource = entries, DisplayMemberPath = "Text",
                SelectedItem = entries.FirstOrDefault(option => option.Id == value) ?? entries[0], MinHeight = 32 };
        }

        private static string Pick(ComboBox field) { return ((GbaOption)field.SelectedItem).Id; }

        private static void AddField(StackPanel group, string name, ComboBox field)
        {
            group.Children.Add(new Label { Content = name, Target = field, Padding = new Thickness(0),
                Foreground = GbaMenuLook.Brush("#EDF4FA"), Margin = new Thickness(0, 12, 0, 5) });
            group.Children.Add(field);
        }

        private static void AddNote(StackPanel group, string text)
        {
            var note = GbaMenuLook.Text(text, 12, "#B9CADD", FontWeights.Normal);
            note.TextWrapping = TextWrapping.Wrap;
            note.Margin = new Thickness(0, 12, 0, 0);
            group.Children.Add(note);
        }

        private static Border Card(StackPanel fields, int column)
        {
            var card = new Border { Child = fields, Padding = new Thickness(14), CornerRadius = new CornerRadius(10),
                Background = GbaMenuLook.Brush("#182437"), Margin = new Thickness(column == 0 ? 0 : 7, 0, column == 0 ? 7 : 0, 0) };
            Grid.SetColumn(card, column);
            return card;
        }
    }
}
