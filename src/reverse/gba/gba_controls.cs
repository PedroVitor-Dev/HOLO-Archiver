using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;

namespace HoloStudio
{
    internal sealed class GbaControls
    {
        private static readonly string[] PadTokens = ("a b x y back start leftstick rightstick leftshoulder rightshoulder "
            + "dpup dpdown dpleft dpright misc1 misc2 misc3 misc4 misc5 misc6 paddle1 paddle2 paddle3 paddle4 touchpad").Split(' ');
        private static readonly string[] Roles = { "A", "B", "Select", "Start", "Direita", "Esquerda", "Acima", "Abaixo", "R", "L" };
        private static readonly string[] Symbols = { "A", "B", "SELECT", "START", "→", "←", "↑", "↓", "R", "L" };
        internal const string DefaultKeys = "Z,X,RightShift,Enter,Right,Left,Up,Down,S,A";
        private const int Turbo = 10;
        private readonly Func<string> device, layout;
        private readonly Func<string, CancellationToken, Task<string>> capture;
        private readonly Queue<int> pending = new Queue<int>();
        private readonly TextBlock caption;
        private readonly TextBlock[] labels = new TextBlock[Roles.Length];
        private readonly Button turboButton;
        private readonly ComboBox mode;
        private string[] keys, buttons;
        private int waiting = -1;
        private bool padMode;
        private CancellationTokenSource controllerCapture;
        internal readonly StackPanel View = new StackPanel();
        internal string TurboKey { get; private set; }
        internal string Keys { get { return string.Join(",", keys); } }
        internal string Pad { get { return buttons == null ? "" : string.Join(",", buttons); } }

        internal GbaControls(GbaOptions options, Func<string> controller, Func<string> layout,
            Func<string, CancellationToken, Task<string>> capture, GbaPalette palette)
        {
            device = controller;
            this.layout = layout;
            this.capture = capture;
            keys = options.Keys.Split(',');
            buttons = options.Pad.Length == 0 ? null : options.Pad.Split(',');
            TurboKey = options.TurboKey;
            mode = GbaOptions.Choice(new[] { new GbaOption("keys", "Teclado"), new GbaOption("pad", "Controle") }, "keys");
            GbaOptions.AddField(View, "Editar botões de", mode);
            mode.SelectionChanged += (sender, args) => { Cancel(); Refresh(); };
            caption = GbaMenuLook.Text("Selecione um botão para remapear.", 12, "#DDD2EF", FontWeights.Normal);
            caption.TextWrapping = TextWrapping.Wrap;
            caption.MinHeight = 22;
            AutomationProperties.SetLiveSetting(caption, AutomationLiveSetting.Polite);

            var shell = new Border { Background = GbaMenuLook.Brush("#392E59"), BorderBrush = GbaMenuLook.Brush("#645380"),
                MinWidth = 336, BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(26), Padding = new Thickness(12),
                Margin = new Thickness(0, 12, 0, 9) };
            var face = new DockPanel { LastChildFill = true };
            var shoulders = new DockPanel { LastChildFill = false, Margin = new Thickness(3, 0, 3, 5) };
            var left = ButtonFor(9, 74, 40, palette);
            shoulders.Children.Add(left);
            var right = ButtonFor(8, 74, 40, palette);
            DockPanel.SetDock(right, Dock.Right);
            shoulders.Children.Add(right);
            DockPanel.SetDock(shoulders, Dock.Top);
            face.Children.Add(shoulders);

            var bottom = new StackPanel { Orientation = Orientation.Horizontal, HorizontalAlignment = HorizontalAlignment.Center };
            var select = ButtonFor(2, 80, 38, palette);
            select.Margin = new Thickness(0, 0, 8, 0);
            bottom.Children.Add(select);
            bottom.Children.Add(ButtonFor(3, 80, 38, palette));
            DockPanel.SetDock(bottom, Dock.Bottom);
            face.Children.Add(bottom);

            var gameplay = new Grid { Margin = new Thickness(0, 4, 0, 8) };
            gameplay.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            gameplay.ColumnDefinitions.Add(new ColumnDefinition());
            gameplay.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            var directions = new Grid();
            directions.Children.Add(new Border {
                Width = 124, Height = 106, CornerRadius = new CornerRadius(56), Background = GbaMenuLook.Brush("#2F264B"),
                BorderBrush = GbaMenuLook.Brush("#574671"), BorderThickness = new Thickness(1),
                HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center, IsHitTestVisible = false
            });
            var dpad = new UniformGrid { Rows = 3, Columns = 3 };
            int[] placement = { -1, 6, -1, 5, -1, 4, -1, 7, -1 };
            foreach (int button in placement)
                dpad.Children.Add(button < 0 ? (UIElement)new Border() : ButtonFor(button, 48, 37, palette));
            directions.Children.Add(dpad);
            gameplay.Children.Add(directions);
            var actions = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
            var b = ButtonFor(1, 53, 53, palette);
            b.Margin = new Thickness(0, 22, 5, 0);
            actions.Children.Add(b);
            var a = ButtonFor(0, 53, 53, palette);
            a.Margin = new Thickness(0, 0, 0, 22);
            actions.Children.Add(a);
            Grid.SetColumn(actions, 2);
            gameplay.Children.Add(actions);
            face.Children.Add(gameplay);
            shell.Child = face;
            View.Children.Add(new Viewbox { Child = shell, StretchDirection = StretchDirection.DownOnly, Stretch = Stretch.Uniform });
            View.Children.Add(caption);

            var edits = new StackPanel { Orientation = Orientation.Horizontal, Margin = new Thickness(0, 0, 0, 5) };
            var all = GbaMenuLook.Action("Definir todos", false);
            all.Height = 33;
            all.Margin = new Thickness(0, 0, 7, 0);
            all.Click += (sender, args) => Begin(Enumerable.Range(0, Roles.Length));
            edits.Children.Add(all);
            var defaults = GbaMenuLook.Action("Restaurar padrão", false);
            defaults.Height = 33;
            defaults.Click += (sender, args) => {
                Cancel();
                if (EditingPad) {
                    buttons = null;
                } else {
                    keys = DefaultKeys.Split(',');
                    if (keys.Contains(TurboKey)) TurboKey = "Space";
                }
                Refresh();
            };
            edits.Children.Add(defaults);
            View.Children.Add(edits);
            turboButton = GbaMenuLook.Action("", false);
            turboButton.Height = 32;
            turboButton.Click += (sender, args) => Begin(new[] { Turbo });
            View.Children.Add(turboButton);
            Refresh();
        }

        private bool EditingPad { get { return GbaOptions.Pick(mode) == "pad"; } }

        private Button ButtonFor(int index, double width, double height, GbaPalette palette)
        {
            var button = GbaMenuLook.Action("", false, index < 4 ? height / 2 : 7);
            button.Width = width;
            button.MinWidth = width;
            button.Height = height;
            button.Padding = new Thickness(1);
            button.Background = GbaMenuLook.Brush("#221B37");
            var stack = new StackPanel { VerticalAlignment = VerticalAlignment.Center };
            var role = GbaMenuLook.Text(Symbols[index], index <= 1 ? 15 : 10, "#EDE7F8", FontWeights.Bold);
            role.TextAlignment = TextAlignment.Center;
            stack.Children.Add(role);
            labels[index] = GbaMenuLook.Text("", 10, "#FFFFFF", FontWeights.SemiBold);
            labels[index].Foreground = new SolidColorBrush(palette.Accent);
            labels[index].TextAlignment = TextAlignment.Center;
            stack.Children.Add(labels[index]);
            button.Content = stack;
            AutomationProperties.SetName(button, "Remapear " + Roles[index]);
            button.Click += (sender, args) => Begin(new[] { index });
            return button;
        }

        internal void Refresh()
        {
            string[] active = EditingPad ? buttons ?? PadDefaults(layout()) : keys;
            for (int i = 0; i < Roles.Length; i++) {
                labels[i].Text = EditingPad ? PadLabel(active[i]) : KeyLabel(active[i]);
                labels[i].ToolTip = labels[i].Text;
            }
            turboButton.Content = "Atalho do avanço rápido · " + KeyLabel(TurboKey);
        }

        private static string[] PadDefaults(string layout)
        {
            return ((layout == "western" ? "a,b" : "b,a")
                + ",back,start,dpright,dpleft,dpup,dpdown,rightshoulder,leftshoulder").Split(',');
        }

        internal void Cancel()
        {
            waiting = -1;
            pending.Clear();
            var cancellation = controllerCapture;
            controllerCapture = null;
            if (cancellation != null) cancellation.Cancel();
            caption.Text = "Selecione um botão para remapear.";
        }

        private void Begin(IEnumerable<int> slots)
        {
            Cancel();
            foreach (int slot in slots) pending.Enqueue(slot);
            Next();
        }

        private void Next()
        {
            if (pending.Count == 0) { waiting = -1; caption.Text = "Mapeamento atualizado."; return; }
            waiting = pending.Dequeue();
            padMode = waiting != Turbo && EditingPad;
            caption.Text = waiting == Turbo ? "Pressione a tecla do avanço rápido." : "Pressione " +
                (padMode ? "um botão no controle" : "uma tecla") + " para " + Roles[waiting] + ".";
            if (!padMode) return;
            string selected = device();
            if (selected == "keyboard") {
                Cancel();
                caption.Text = "Selecione um controle em Dispositivo para capturar botões.";
                return;
            }
            Capture(selected);
        }

        private async void Capture(string selected)
        {
            var cancellation = new CancellationTokenSource();
            controllerCapture = cancellation;
            try {
                string token = await capture(selected, cancellation.Token);
                if (controllerCapture != cancellation) return;
                controllerCapture = null;
                if (!PadTokens.Contains(token)) {
                    Cancel();
                    caption.Text = "Botão indisponível. Confira o controle e tente novamente.";
                    return;
                }
                if (buttons == null) buttons = PadDefaults(layout());
                Swap(buttons, waiting, token);
                Refresh();
                Next();
            } catch (Exception) {
                if (controllerCapture == cancellation) {
                    controllerCapture = null;
                    Cancel();
                    caption.Text = "Nenhum botão foi recebido do controle selecionado.";
                }
            } finally { cancellation.Dispose(); }
        }

        internal void KeyDown(object sender, KeyEventArgs args)
        {
            if (waiting < 0) return;
            args.Handled = true;
            if (args.Key == Key.Escape) { Cancel(); return; }
            if (padMode || args.IsRepeat) return;
            string key = KeyToken(args.Key);
            if (key == null) {
                caption.Text = "Use uma letra, número, seta ou tecla de ação.";
                return;
            }
            if (waiting == Turbo) {
                if (keys.Contains(key)) { caption.Text = "Essa tecla já está em uso pelo jogo."; return; }
                TurboKey = key;
            } else {
                if (key == TurboKey) { caption.Text = "Essa tecla pertence ao avanço rápido."; return; }
                Swap(keys, waiting, key);
            }
            Refresh();
            Next();
        }

        private static void Swap(string[] map, int slot, string token)
        {
            int previous = Array.IndexOf(map, token);
            if (previous >= 0) map[previous] = map[slot];
            map[slot] = token;
        }

        internal static bool ValidMap(string map, bool pad)
        {
            var values = map.Split(',');
            return values.Length == Roles.Length && values.Distinct().Count() == Roles.Length &&
                values.All(value => pad ? PadTokens.Contains(value) : ValidKey(value));
        }

        internal static bool ValidKey(string token)
        {
            return token.Length == 1 && (token[0] >= 'A' && token[0] <= 'Z' || token[0] >= '0' && token[0] <= '9') ||
                (token.Length == 7 && token.StartsWith("Numpad", StringComparison.Ordinal) && token[6] >= '0' && token[6] <= '9') ||
                new[] { "Up", "Down", "Left", "Right", "Enter", "Space", "Tab", "Backspace", "LeftShift", "RightShift" }.Contains(token);
        }

        private static string KeyToken(Key key)
        {
            if (key >= Key.A && key <= Key.Z) return key.ToString();
            if (key >= Key.D0 && key <= Key.D9) return key.ToString().Substring(1);
            if (key >= Key.NumPad0 && key <= Key.NumPad9) return "Numpad" + ((int)key - (int)Key.NumPad0).ToString();
            if (key == Key.Return) return "Enter";
            if (key == Key.Back) return "Backspace";
            string token = key.ToString();
            return ValidKey(token) ? token : null;
        }

        private static string KeyLabel(string token)
        {
            if (token.StartsWith("Numpad", StringComparison.Ordinal)) return "Num " + token[6];
            switch (token) {
                case "Space": return "Espaço";
                case "LeftShift": return "Shift E";
                case "RightShift": return "Shift D";
                case "Up": return "Seta ↑";
                case "Down": return "Seta ↓";
                case "Left": return "Seta ←";
                case "Right": return "Seta →";
                case "Backspace": return "Back";
                default: return token;
            }
        }

        private static string PadLabel(string token)
        {
            switch (token) {
                case "a": return "Sul";
                case "b": return "Leste";
                case "x": return "Oeste";
                case "y": return "Norte";
                case "dpup": return "D-pad ↑";
                case "dpdown": return "D-pad ↓";
                case "dpleft": return "D-pad ←";
                case "dpright": return "D-pad →";
                case "leftshoulder": return "LB";
                case "rightshoulder": return "RB";
                default: return token;
            }
        }
    }
}
