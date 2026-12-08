using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media;

namespace HoloStudio
{
    internal sealed class GbaOption
    {
        internal readonly string Id;
        internal GbaOption(string id, string text) { Id = id; Text = MenuText.T(text); }
        public string Text { get; private set; }
    }

    internal sealed class GbaOptions
    {
        private static readonly GbaOption[] ControllerModes = {
            new GbaOption("auto", "Automático · primeiro controle"),
            new GbaOption("keyboard", "Somente teclado"),
        };
        private static readonly GbaOption[] Layouts = {
#if HOLO_N64
            new GbaOption("gba", "Nintendo 64 · A à direita"),
#else
            new GbaOption("gba", "GBA / Nintendo · A à direita"),
#endif
            new GbaOption("western", "Xbox / PlayStation · A embaixo"),
        };
        private static readonly GbaOption[] Limits = {
            new GbaOption("0", "Cadência do jogo"),
            new GbaOption("30", "30 FPS"), new GbaOption("45", "45 FPS"), new GbaOption("60", "60 FPS"),
        };
        private static readonly GbaOption[] Images = {
#if HOLO_N64
            new GbaOption("original", "Pixels originais (padrão)"),
            new GbaOption("linear", "Filtragem suave"),
#else
            new GbaOption("original", "Cores originais (padrão)"),
            new GbaOption("lcd", "Simulação do LCD do GBA"),
#endif
        };
#if HOLO_N64
        private static readonly GbaOption[] Aspects = {
            new GbaOption("original", "4:3 · original"), new GbaOption("wide", "16:9 · widescreen"),
        };
        internal string Aspect = "original";
#endif
        private static readonly GbaOption[] Speeds = {
            new GbaOption("0", "Desativado"),
            new GbaOption("2", "2×"), new GbaOption("3", "3×"), new GbaOption("4", "4× (padrão)"),
        };

        internal string Controller = "auto", Layout = "gba", Limit = "0", Image = "original";
        internal bool Vsync = true;
        internal string Keys = GbaControls.DefaultKeys, Pad = "", TurboKey = "Space", Speed = "4";

        private static bool DeviceKey(string value) { return Regex.IsMatch(value, @"\A[0-9a-f]{64}\z"); }

        internal static GbaOptions Load(string path, string priorPath, string legacyPath)
        {
            var result = new GbaOptions();
            try {
                if (!File.Exists(path)) path = File.Exists(priorPath) ? priorPath : legacyPath;
                if (!File.Exists(path) || new FileInfo(path).Length > 4096) return result;
                string[] lines = File.ReadAllLines(path, Encoding.UTF8);
#if HOLO_N64
                if (lines.Length == 10) {
                    if (Aspects.Any(choice => choice.Id == lines[9])) result.Aspect = lines[9];
                    Array.Resize(ref lines, 9);
                }
#endif
                if (lines.Length != 4 && lines.Length != 5 && lines.Length != 9) return result;
                if (ControllerModes.Any(choice => choice.Id == lines[0]) || DeviceKey(lines[0]))
                    result.Controller = lines[0];
                if (Layouts.Any(choice => choice.Id == lines[1])) result.Layout = lines[1];
                if (Limits.Any(choice => choice.Id == lines[2])) result.Limit = lines[2];
                result.Vsync = lines[3] != "off";
                if (lines.Length >= 5 && Images.Any(choice => choice.Id == lines[4])) result.Image = lines[4];
                if (lines.Length == 9) {
                    if (GbaControls.ValidMap(lines[5], false)) result.Keys = lines[5];
                    if (GbaControls.ValidMap(lines[6], true)) result.Pad = lines[6];
                    if (GbaControls.ValidKey(lines[7])) result.TurboKey = lines[7];
                    if (Speeds.Any(choice => choice.Id == lines[8])) result.Speed = lines[8];
                    if (result.Keys.Split(',').Contains(result.TurboKey)) result.Speed = "0";
                }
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
                File.WriteAllLines(temporary, new[] { Controller, Layout, Limit, Vsync ? "on" : "off", Image,
                    Keys, Pad, TurboKey, Speed,
#if HOLO_N64
                    Aspect,
#endif
                }, Encoding.UTF8);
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

        internal GbaOptions Show(Window owner, IList<GbaOption> detected,
            Func<string, CancellationToken, Task<string>> capture, GbaPalette palette, Action quit = null)
        {
            var inputs = new List<GbaOption>(ControllerModes);
            if (detected != null) inputs.AddRange(detected);
            if (!inputs.Any(choice => choice.Id == Controller))
                inputs.Add(new GbaOption(Controller, "Controle preferido · desconectado"));

            var input = Choice(inputs, Controller);
            var layout = Choice(Layouts, Layout);
            var limit = Choice(Limits, Limit);
            var image = Choice(Images, Image);
            var speed = Choice(Speeds, Speed);
            var vsync = new CheckBox {
                Content = MenuText.T("Sincronizar com o monitor (VSync)"), IsChecked = Vsync,
                Foreground = GbaMenuLook.Brush("#EDF4FA"), Margin = new Thickness(0, 17, 0, 0)
            };
            var window = new Window {
                Owner = owner, Title = quit == null ? MenuText.T("Configurações do jogo") : MenuText.T("Jogo pausado"), Width = 760, MinWidth = 640,
                SizeToContent = SizeToContent.Height,
                WindowStartupLocation = owner == null ? WindowStartupLocation.CenterScreen : WindowStartupLocation.CenterOwner,
                MaxHeight = Math.Max(350, SystemParameters.WorkArea.Height - 40),
                ShowInTaskbar = owner == null, Background = GbaMenuLook.Brush("#151326"),
                FlowDirection = MenuText.Direction
            };
            var content = new DockPanel { Margin = new Thickness(18) };
            var columns = new Grid { Margin = new Thickness(0, 0, 5, 12) };
            columns.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1.35, GridUnitType.Star) });
            columns.ColumnDefinitions.Add(new ColumnDefinition());
            var controls = new StackPanel();
            controls.Children.Add(GbaMenuLook.Text(MenuText.T("Controles"), 17, "#EDF4FA", FontWeights.SemiBold));
            AddField(controls, MenuText.T("Dispositivo"), input);
            AddField(controls, MenuText.T("Padrão dos botões"), layout);
            string held = detected == null ? MenuText.T("Detecção indisponível. O teclado continua disponível.")
                : detected.Count == 0 ? MenuText.T("Nenhum controle detectado. O modo automático aceita conexões durante o jogo.") : "";
            if (held.Length != 0) AddNote(controls, held);
            var bindings = new GbaControls(this, () => Pick(input), () => Pick(layout), capture, palette);
            input.SelectionChanged += (sender, e) => { bindings.Cancel(); bindings.Refresh(); };
            layout.SelectionChanged += (sender, e) => { bindings.Cancel(); bindings.Refresh(); };
            controls.Children.Add(bindings.View);
            AddField(controls, MenuText.T("Velocidade do avanço rápido"), speed);
            columns.Children.Add(Card(controls, 0));
            var video = new StackPanel();
            video.Children.Add(GbaMenuLook.Text(MenuText.T("Vídeo"), 17, "#EDF4FA", FontWeights.SemiBold));
            AddField(video, MenuText.T("Imagem"), image);
#if HOLO_N64
            var aspect = Choice(Aspects, Aspect);
            AddField(video, MenuText.T("Proporção"), aspect);
#endif
            AddField(video, MenuText.T("Limite de FPS"), limit);
            video.Children.Add(vsync);
            AddNote(video, MenuText.T("O limite de FPS controla a exibição. No avanço rápido, o jogo e o áudio aceleram juntos."));
            video.Children.Add(GbaMenuLook.Text(MenuText.T("Atalhos do jogo"), 15, "#EDF4FA", FontWeights.SemiBold));
            string pause =
#if HOLO_N64
                MenuText.T("menu de pausa");
#else
                MenuText.T("menu do jogo");
#endif
            AddNote(video, MenuText.T("Shift + F1–F12 · salvar no slot") + "\n" + MenuText.T("F1–F12 · carregar o slot") + "\n"
                + MenuText.T("Alt + Enter · tela cheia") + "\nEsc · " + pause);
            columns.Children.Add(Card(video, 1));

            var actions = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Right };
            if (quit != null) {
                var exit = GbaMenuLook.Action(MenuText.T("Voltar ao menu"), false);
                exit.Width = 132;
                exit.Margin = new Thickness(0, 0, 8, 0);
                exit.Click += (sender, e) => { quit(); window.DialogResult = false; };
                actions.Children.Add(exit);
            }
            var cancel = GbaMenuLook.Action(quit == null ? MenuText.T("Cancelar") : MenuText.T("Retomar"), false);
            cancel.Width = 100;
            cancel.IsCancel = true;
            actions.Children.Add(cancel);
            var apply = GbaMenuLook.Action(quit == null ? MenuText.T("Salvar") : MenuText.T("Salvar e retomar"), true);
            apply.Background = new SolidColorBrush(palette.Accent);
            apply.Width = quit == null ? 108 : 138;
            apply.Margin = new Thickness(8, 0, 0, 0);
            apply.IsDefault = true;
            apply.Click += (sender, e) => window.DialogResult = true;
            actions.Children.Add(apply);
            DockPanel.SetDock(actions, Dock.Bottom);
            content.Children.Add(actions);
            content.Children.Add(new ScrollViewer { Content = columns, VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled });
            window.Content = content;
            window.PreviewKeyDown += bindings.KeyDown;
            window.Closed += (sender, args) => bindings.Cancel();
            if (window.ShowDialog() != true) return null;
            return new GbaOptions { Controller = Pick(input), Layout = Pick(layout), Limit = Pick(limit),
                Image = Pick(image), Vsync = vsync.IsChecked == true, Keys = bindings.Keys, Pad = bindings.Pad,
                TurboKey = bindings.TurboKey, Speed = Pick(speed),
#if HOLO_N64
                Aspect = Pick(aspect),
#endif
            };
        }

        internal static ComboBox Choice(IEnumerable<GbaOption> options, string value)
        {
            var entries = options.ToList();
            return new ComboBox { ItemsSource = entries, DisplayMemberPath = "Text",
                SelectedItem = entries.FirstOrDefault(option => option.Id == value) ?? entries[0],
                MinHeight = 32, Style = ChoiceStyle() };
        }

        internal static string Pick(ComboBox field) { return ((GbaOption)field.SelectedItem).Id; }

        internal static void AddField(StackPanel group, string name, ComboBox field)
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
                Background = GbaMenuLook.Brush("#241C36"), BorderBrush = GbaMenuLook.Brush("#443657"),
                BorderThickness = new Thickness(1), Margin = new Thickness(column == 0 ? 0 : 7, 0, column == 0 ? 7 : 0, 0) };
            Grid.SetColumn(card, column);
            return card;
        }

        private static Style choiceStyle;
        private static Style ChoiceStyle()
        {
            if (choiceStyle == null)
                choiceStyle = (Style)XamlReader.Parse(@"<Style xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'
 xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' TargetType='{x:Type ComboBox}'>
 <Setter Property='Foreground' Value='#F3EBFB'/>
 <Setter Property='ItemContainerStyle'><Setter.Value><Style TargetType='{x:Type ComboBoxItem}'>
  <Setter Property='Foreground' Value='#F3EBFB'/><Setter Property='Template'><Setter.Value>
   <ControlTemplate TargetType='{x:Type ComboBoxItem}'>
    <Border x:Name='Item' Padding='9,6' Background='Transparent'><ContentPresenter/></Border>
    <ControlTemplate.Triggers>
     <Trigger Property='IsHighlighted' Value='True'><Setter TargetName='Item' Property='Background' Value='#514268'/></Trigger>
     <Trigger Property='IsSelected' Value='True'><Setter TargetName='Item' Property='Background' Value='#3C3157'/></Trigger>
    </ControlTemplate.Triggers>
   </ControlTemplate></Setter.Value></Setter>
 </Style></Setter.Value></Setter>
 <Setter Property='Template'><Setter.Value><ControlTemplate TargetType='{x:Type ComboBox}'>
  <Grid>
   <ToggleButton Focusable='False' ClickMode='Press' IsChecked='{Binding IsDropDownOpen, RelativeSource={RelativeSource TemplatedParent}, Mode=TwoWay}'>
    <ToggleButton.Template><ControlTemplate TargetType='{x:Type ToggleButton}'>
     <Border x:Name='ButtonBody' Background='#181427' BorderBrush='#645380' BorderThickness='1' CornerRadius='6' Padding='9,6'>
      <ContentPresenter VerticalAlignment='Center'/>
     </Border>
     <ControlTemplate.Triggers>
      <Trigger Property='IsMouseOver' Value='True'><Setter TargetName='ButtonBody' Property='BorderBrush' Value='#A290CD'/></Trigger>
     </ControlTemplate.Triggers>
    </ControlTemplate></ToggleButton.Template>
    <DockPanel>
     <TextBlock DockPanel.Dock='Right' Text='⌄' Foreground='#D1BFEE' Margin='8,0,0,0'/>
     <TextBlock Foreground='#F3EBFB' TextTrimming='CharacterEllipsis'
                Text='{Binding SelectedItem.Text, RelativeSource={RelativeSource AncestorType={x:Type ComboBox}}}'/>
    </DockPanel>
   </ToggleButton>
   <Popup x:Name='PART_Popup' Placement='Bottom' IsOpen='{TemplateBinding IsDropDownOpen}' AllowsTransparency='True'
          PlacementTarget='{Binding RelativeSource={RelativeSource TemplatedParent}}'>
    <Border CornerRadius='6' Background='#241C36' BorderBrush='#766490' BorderThickness='1'
            MinWidth='{Binding ActualWidth, RelativeSource={RelativeSource TemplatedParent}}'>
     <ScrollViewer MaxHeight='220'><ItemsPresenter/></ScrollViewer>
    </Border>
   </Popup>
  </Grid>
 </ControlTemplate></Setter.Value></Setter>
</Style>");
            return choiceStyle;
        }
    }
}
