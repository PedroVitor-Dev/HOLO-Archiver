using System;
using System.Linq;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Documents;
using System.Windows.Media;
using System.Windows.Media.Imaging;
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
        public string Label { get { return MenuText.T(Name); } }
        public string AccessibleName { get { return MenuText.T(Name); } }

        private GbaPalette(string id, string name, string accent, string glow)
        {
            Id = id;
            Name = name;
            Accent = (Color)ColorConverter.ConvertFromString(accent);
            Glow = (Color)ColorConverter.ConvertFromString(glow);
        }

        internal static GbaPalette Find(string id) { return All.FirstOrDefault(value => value.Id == id); }
    }

    /// <summary>
    /// Texts of the game menu. In the Studio they follow its catalog; in a recompiled game, the table the engine
    /// writes into it in the language chosen in HOLO.
    /// </summary>
    internal static class MenuText
    {
        internal static Func<string, string> Translate = text => text;
        internal static bool RightToLeft { get; set; }

        internal static string T(string text) { return text == null ? null : Translate(text); }

        internal static string F(string format, params object[] args) { return string.Format(T(format), args); }

        /// <summary>Translates the descriptions of a file dialog filter, keeping the patterns.</summary>
        internal static string Filter(string filter)
        {
            string[] parts = filter.Split('|');
            for (int i = 0; i < parts.Length; i += 2)
                parts[i] = T(parts[i]);
            return string.Join("|", parts);
        }

        internal static FlowDirection Direction { get { return RightToLeft ? FlowDirection.RightToLeft : FlowDirection.LeftToRight; } }
    }

    // The design editor and the generated launcher render the same controls.
    internal sealed class GbaMenuLook
    {
        internal const double PreviewWidth = 560, PreviewHeight = 360;
        internal readonly Grid Root = new Grid();
        internal readonly Button Play, ChooseRom, Controls, Exit;
        internal readonly TextBlock Status;
        private readonly TextBlock title, subtitle, platform;
        private readonly Border hero, light;
        private readonly Viewbox display;
        private readonly Grid heroContent, screen;
        private readonly StackPanel heroText;
        private readonly Path cartridge;
        private readonly Image artwork;
        private bool narrow;

        internal GbaMenuLook()
        {
            Root.Background = Brush("#151326");
            Root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
            Root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            Root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            TextOptions.SetTextFormattingMode(Root, TextFormattingMode.Display);
            Root.SetValue(TextElement.FontFamilyProperty, new FontFamily("Segoe UI"));

            heroContent = new Grid { Margin = new Thickness(20) };
            heroContent.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1.08, GridUnitType.Star) });
            heroContent.ColumnDefinitions.Add(new ColumnDefinition {});
            heroContent.RowDefinitions.Add(new RowDefinition {});
            heroContent.RowDefinitions.Add(new RowDefinition { Height = new GridLength(0) });
            hero = new Border { Margin = new Thickness(14, 14, 14, 0), CornerRadius = new CornerRadius(18),
                BorderThickness = new Thickness(1), Child = heroContent };
            Root.Children.Add(hero);

            screen = new Grid { Width = 240, Height = 160, ClipToBounds = true, Background = Brush("#17152C") };
            artwork = new Image { Stretch = Stretch.Uniform, Visibility = Visibility.Collapsed, IsHitTestVisible = false };
            RenderOptions.SetBitmapScalingMode(artwork, BitmapScalingMode.NearestNeighbor);
            screen.Children.Add(artwork);
            cartridge = new Path {
                Width = 91, Height = 72, Stretch = Stretch.Uniform,
                HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center,
                StrokeThickness = 1.6, Opacity = 0.68,
                StrokeLineJoin = PenLineJoin.Round, IsHitTestVisible = false,
                Data = Geometry.Parse("M9,8 H94 L106,20 V83 H9 Z M20,18 H82 L95,30 V56 H20 Z M29,83 V68 H86 V83 M36,72 V79 M45,72 V79 M54,72 V79 M63,72 V79 M72,72 V79 M81,72 V79")
            };
            screen.Children.Add(cartridge);
            var bezel = new Border {
                Background = Brush("#201B34"), BorderBrush = Brush("#584A78"),
                BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(10),
                Padding = new Thickness(7), Child = screen
            };
            display = new Viewbox { Child = bezel, Stretch = Stretch.Uniform, Margin = new Thickness(8, 0, 0, 0) };
            Grid.SetColumn(display, 1);
            heroContent.Children.Add(display);

            heroText = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 12, 0) };
            var badge = new StackPanel { Orientation = Orientation.Horizontal };
            light = new Border { Width = 6, Height = 6, CornerRadius = new CornerRadius(3),
                VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(0, 0, 7, 0) };
            platform = Text("GAME BOY ADVANCE", 10, "#E6DCF7", FontWeights.Bold);
            badge.Children.Add(light);
            badge.Children.Add(platform);
            title = Text("", 27, "#FAF7FF", FontWeights.SemiBold);
            title.Margin = new Thickness(0, 7, 0, 0);
            title.TextWrapping = TextWrapping.Wrap;
            title.TextTrimming = TextTrimming.CharacterEllipsis;
            title.MaxHeight = 96;
            subtitle = Text("", 13, "#DFD6EB", FontWeights.Normal);
            subtitle.Margin = new Thickness(0, 6, 0, 0);
            subtitle.TextWrapping = TextWrapping.Wrap;
            subtitle.TextTrimming = TextTrimming.CharacterEllipsis;
            subtitle.MaxHeight = 40;
            heroText.Children.Add(badge);
            heroText.Children.Add(title);
            heroText.Children.Add(subtitle);
            heroContent.Children.Add(heroText);

            var row = new Grid { Margin = new Thickness(16, 14, 16, 0) };
            row.ColumnDefinitions.Add(new ColumnDefinition());
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            Play = Action(MenuText.T("Jogar"), true);
            Play.Margin = new Thickness(0, 0, 8, 0);
            Play.IsDefault = true;
            row.Children.Add(Play);
            Controls = Action(MenuText.T("Configurações"), false);
            Controls.Margin = new Thickness(0, 0, 8, 0);
            Grid.SetColumn(Controls, 1);
            row.Children.Add(Controls);
            Exit = Action(MenuText.T("Sair"), false);
            Grid.SetColumn(Exit, 2);
            row.Children.Add(Exit);
            Grid.SetRow(row, 1);
            Root.Children.Add(row);

            var footer = new DockPanel { Margin = new Thickness(16, 9, 16, 12) };
            ChooseRom = Action(MenuText.T("Selecionar ROM…"), false);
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
            Root.SizeChanged += (sender, args) => Reflow(args.NewSize.Width < 500);
            Apply(MenuText.T("Seu jogo"), "", MenuText.T("Jogar"), GbaPalette.All[0]);
        }

        private void Reflow(bool stack)
        {
            if (stack == narrow) return;
            narrow = stack;
            Grid.SetColumn(display, stack ? 0 : 1);
            Grid.SetColumnSpan(display, stack ? 2 : 1);
            Grid.SetColumnSpan(heroText, stack ? 2 : 1);
            Grid.SetRow(heroText, stack ? 1 : 0);
            heroContent.RowDefinitions[1].Height = stack ? GridLength.Auto : new GridLength(0);
            display.Margin = stack ? new Thickness(0, 0, 0, 10) : new Thickness(8, 0, 0, 0);
            heroText.Margin = stack ? new Thickness(0) : new Thickness(0, 0, 12, 0);
            title.FontSize = stack ? 22 : 27;
        }

        internal static BitmapSource LoadArtwork(System.IO.Stream stream)
        {
            long position = stream.Position;
            var decoder = BitmapDecoder.Create(stream, BitmapCreateOptions.DelayCreation, BitmapCacheOption.None);
            var first = decoder.Frames[0];
            if (first.PixelWidth < 16 || first.PixelHeight < 16 || first.PixelWidth > 4096 || first.PixelHeight > 4096)
                throw new System.IO.InvalidDataException(MenuText.T("Use uma imagem com 16 a 4096 pixels em cada lado."));
            stream.Position = position;
            var bitmap = new BitmapImage();
            bitmap.BeginInit();
            bitmap.StreamSource = stream;
            bitmap.CacheOption = BitmapCacheOption.OnLoad;
            if (first.PixelWidth >= first.PixelHeight && first.PixelWidth > 960) bitmap.DecodePixelWidth = 960;
            else if (first.PixelHeight > 960) bitmap.DecodePixelHeight = 960;
            bitmap.EndInit();
            bitmap.Freeze();
            return bitmap;
        }

        internal void UseArtwork(ImageSource source)
        {
            artwork.Source = source;
            artwork.Visibility = source == null ? Visibility.Collapsed : Visibility.Visible;
            cartridge.Visibility = source == null ? Visibility.Visible : Visibility.Collapsed;
        }

        internal void UseNintendo64(bool selected)
        {
            platform.Text = selected ? "NINTENDO 64" : "GAME BOY ADVANCE";
            screen.Height = selected ? 180 : 160;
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
            light.Background = new SolidColorBrush(palette.Accent);
            cartridge.Stroke = new SolidColorBrush(palette.Accent);
            hero.Background = new LinearGradientBrush(palette.Glow, (Color)ColorConverter.ConvertFromString("#241C38"), 34);
            hero.BorderBrush = new SolidColorBrush(Color.FromArgb(120, palette.Accent.R, palette.Accent.G, palette.Accent.B));
        }

        internal static Brush Brush(string hex) { return (Brush)new BrushConverter().ConvertFromString(hex); }

        internal static TextBlock Text(string value, double size, string color, FontWeight weight)
        {
            return new TextBlock { Text = value, FontSize = size, Foreground = Brush(color), FontWeight = weight };
        }

        internal static Button Action(string content, bool primary, double radius = 8)
        {
            var button = new Button {
                Content = content, Height = 45, MinWidth = primary ? 0 : 66, Padding = new Thickness(13, 0, 13, 0),
                Foreground = Brush(primary ? "#101B22" : "#E7EFF8"),
                Background = Brush("#2A233D"), BorderBrush = Brush("#56496D"),
                BorderThickness = new Thickness(primary ? 0 : 1), FontWeight = FontWeights.SemiBold,
                Cursor = System.Windows.Input.Cursors.Hand
            };
            var border = new FrameworkElementFactory(typeof(Border), "Surface");
            border.SetValue(Border.CornerRadiusProperty, new CornerRadius(radius));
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
