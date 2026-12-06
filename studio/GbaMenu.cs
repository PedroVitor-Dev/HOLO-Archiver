using System;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Shapes;

namespace HoloStudio
{
    internal sealed class GbaPalette
    {
        internal static readonly GbaPalette[] All = {
            new GbaPalette("mint", "Menta", "#6BE7BC", "#1B423D"),
            new GbaPalette("violet", "Violeta", "#C7B6FF", "#3D315B"),
            new GbaPalette("blue", "Azul", "#89D8FF", "#203F60"),
            new GbaPalette("amber", "Âmbar", "#FFD183", "#514137"),
        };

        internal readonly string Id, Name;
        internal readonly Color Accent, Glow;
        public Brush Swatch { get { return new SolidColorBrush(Accent); } }
        public string Label { get { return Name; } }
        public string AccessibleName { get { return Name; } }

        private GbaPalette(string id, string name, string accent, string glow)
        {
            Id = id;
            Name = name;
            Accent = (Color)ColorConverter.ConvertFromString(accent);
            Glow = (Color)ColorConverter.ConvertFromString(glow);
        }

        internal static GbaPalette Find(string id) { return All.FirstOrDefault(value => value.Id == id); }
    }

    // The design editor and the generated launcher render the same controls.
    internal sealed class GbaMenuLook
    {
        internal const double PreviewWidth = 560, PreviewHeight = 360;
        internal readonly Grid Root = new Grid();
        internal readonly Button Play, ChooseRom, Controls, Exit;
        internal readonly TextBlock Status;
        private readonly TextBlock title, subtitle, platform;
        private readonly Border hero;
        private readonly Path cartridge;

        internal GbaMenuLook()
        {
            Root.Background = Brush("#101826");
            Root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            Root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            Root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            TextOptions.SetTextFormattingMode(Root, TextFormattingMode.Display);
            Root.SetValue(TextElement.FontFamilyProperty, new FontFamily("Segoe UI"));

            var heroContent = new Grid { Margin = new Thickness(26, 18, 26, 18) };
            hero = new Border { Margin = new Thickness(16, 16, 16, 0), CornerRadius = new CornerRadius(13),
                ClipToBounds = true, Child = heroContent };
            Root.Children.Add(hero);

            cartridge = new Path {
                Width = 121, Height = 94, Stretch = Stretch.Uniform,
                HorizontalAlignment = HorizontalAlignment.Right, VerticalAlignment = VerticalAlignment.Center,
                Margin = new Thickness(0, 0, 4, 0), StrokeThickness = 1.5, Opacity = 0.33,
                StrokeLineJoin = PenLineJoin.Round, IsHitTestVisible = false,
                Data = Geometry.Parse("M9,8 H94 L106,20 V83 H9 Z M20,18 H82 L95,30 V56 H20 Z M29,83 V68 H86 V83 M36,72 V79 M45,72 V79 M54,72 V79 M63,72 V79 M72,72 V79 M81,72 V79")
            };
            heroContent.Children.Add(cartridge);

            var heroText = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 78, 0) };
            platform = Text("GAME BOY ADVANCE", 11, "#C5D7E6", FontWeights.SemiBold);
            title = Text("", 31, "#F3F8FE", FontWeights.SemiBold);
            title.Margin = new Thickness(0, 7, 0, 0);
            title.TextWrapping = TextWrapping.Wrap;
            title.TextTrimming = TextTrimming.CharacterEllipsis;
            title.MaxHeight = 78;
            subtitle = Text("", 14, "#D1DFEA", FontWeights.Normal);
            subtitle.Margin = new Thickness(0, 6, 0, 0);
            subtitle.TextWrapping = TextWrapping.Wrap;
            subtitle.TextTrimming = TextTrimming.CharacterEllipsis;
            subtitle.MaxHeight = 40;
            heroText.Children.Add(platform);
            heroText.Children.Add(title);
            heroText.Children.Add(subtitle);
            heroContent.Children.Add(heroText);

            var row = new Grid { Margin = new Thickness(16, 14, 16, 0) };
            row.ColumnDefinitions.Add(new ColumnDefinition());
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Play = Action("Jogar", true);
            Play.Margin = new Thickness(0, 0, 8, 0);
            Play.IsDefault = true;
            row.Children.Add(Play);
            Controls = Action("Configurações", false);
            Controls.Margin = new Thickness(0, 0, 8, 0);
            Grid.SetColumn(Controls, 1);
            row.Children.Add(Controls);
            Exit = Action("Sair", false);
            Grid.SetColumn(Exit, 2);
            row.Children.Add(Exit);
            Grid.SetRow(row, 1);
            Root.Children.Add(row);

            var footer = new DockPanel { Margin = new Thickness(16, 9, 16, 12) };
            ChooseRom = Action("Selecionar ROM…", false);
            ChooseRom.Height = 31;
            ChooseRom.FontSize = 12;
            ChooseRom.Margin = new Thickness(8, 0, 0, 0);
            DockPanel.SetDock(ChooseRom, Dock.Right);
            footer.Children.Add(ChooseRom);
            Status = Text("", 12, "#B9CADD", FontWeights.Normal);
            Status.Margin = new Thickness(1, 0, 0, 0);
            Status.VerticalAlignment = VerticalAlignment.Center;
            Status.TextTrimming = TextTrimming.CharacterEllipsis;
            AutomationProperties.SetLiveSetting(Status, AutomationLiveSetting.Polite);
            footer.Children.Add(Status);
            Grid.SetRow(footer, 2);
            Root.Children.Add(footer);
            Apply("Seu jogo", "", "Jogar", GbaPalette.All[0]);
        }

        internal void Apply(string menuTitle, string menuSubtitle, string playLabel, GbaPalette palette)
        {
            title.Text = menuTitle;
            title.ToolTip = menuTitle;
            subtitle.Text = menuSubtitle;
            subtitle.ToolTip = menuSubtitle;
            subtitle.Visibility = string.IsNullOrEmpty(menuSubtitle) ? Visibility.Collapsed : Visibility.Visible;
            Play.Content = playLabel;
            Play.ToolTip = playLabel;
            Play.Background = new SolidColorBrush(palette.Accent);
            platform.Foreground = new SolidColorBrush(palette.Accent);
            cartridge.Stroke = new SolidColorBrush(palette.Accent);
            hero.Background = new LinearGradientBrush(palette.Glow, (Color)ColorConverter.ConvertFromString("#172235"), 26);
        }

        internal static Brush Brush(string hex) { return (Brush)new BrushConverter().ConvertFromString(hex); }

        internal static TextBlock Text(string value, double size, string color, FontWeight weight)
        {
            return new TextBlock { Text = value, FontSize = size, Foreground = Brush(color), FontWeight = weight };
        }

        internal static Button Action(string content, bool primary)
        {
            var button = new Button {
                Content = content, Height = 45, MinWidth = primary ? 0 : 66, Padding = new Thickness(13, 0, 13, 0),
                Foreground = Brush(primary ? "#101B22" : "#E7EFF8"),
                Background = Brush("#213046"), BorderBrush = Brush("#42536A"),
                BorderThickness = new Thickness(primary ? 0 : 1), FontWeight = FontWeights.SemiBold,
                Cursor = System.Windows.Input.Cursors.Hand
            };
            var border = new FrameworkElementFactory(typeof(Border), "Surface");
            border.SetValue(Border.CornerRadiusProperty, new CornerRadius(8));
            border.SetBinding(Border.BackgroundProperty, new System.Windows.Data.Binding("Background") { RelativeSource = System.Windows.Data.RelativeSource.TemplatedParent });
            border.SetBinding(Border.BorderBrushProperty, new System.Windows.Data.Binding("BorderBrush") { RelativeSource = System.Windows.Data.RelativeSource.TemplatedParent });
            border.SetBinding(Border.BorderThicknessProperty, new System.Windows.Data.Binding("BorderThickness") { RelativeSource = System.Windows.Data.RelativeSource.TemplatedParent });
            border.SetBinding(Border.PaddingProperty, new System.Windows.Data.Binding("Padding") { RelativeSource = System.Windows.Data.RelativeSource.TemplatedParent });
            var presenter = new FrameworkElementFactory(typeof(ContentPresenter));
            presenter.SetValue(FrameworkElement.HorizontalAlignmentProperty, HorizontalAlignment.Center);
            presenter.SetValue(FrameworkElement.VerticalAlignmentProperty, VerticalAlignment.Center);
            presenter.SetValue(TextBlock.FontFamilyProperty, new FontFamily("Segoe UI"));
            presenter.SetValue(TextBlock.TextTrimmingProperty, TextTrimming.CharacterEllipsis);
            border.AppendChild(presenter);
            var template = new ControlTemplate(typeof(Button)) { VisualTree = border };
            var hover = new Trigger { Property = UIElement.IsMouseOverProperty, Value = true };
            hover.Setters.Add(new Setter(UIElement.OpacityProperty, 0.84, "Surface"));
            template.Triggers.Add(hover);
            var focus = new Trigger { Property = UIElement.IsKeyboardFocusedProperty, Value = true };
            focus.Setters.Add(new Setter(Border.BorderBrushProperty, Brushes.White, "Surface"));
            focus.Setters.Add(new Setter(Border.BorderThicknessProperty, new Thickness(2), "Surface"));
            template.Triggers.Add(focus);
            var disabled = new Trigger { Property = UIElement.IsEnabledProperty, Value = false };
            disabled.Setters.Add(new Setter(UIElement.OpacityProperty, 0.48, "Surface"));
            template.Triggers.Add(disabled);
            button.Template = template;
            return button;
        }
    }
}
