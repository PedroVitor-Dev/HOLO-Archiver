using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace HoloStudio
{
    internal enum ThemeMode { System, Light, Dark }

    /// <summary>Attached properties used by the XAML templates to draw HOLO line icons.</summary>
    public static class Glyph
    {
        public static readonly DependencyProperty LineProperty = DependencyProperty.RegisterAttached(
            "Line", typeof(Geometry), typeof(Glyph), new FrameworkPropertyMetadata(null));
        public static readonly DependencyProperty AccentProperty = DependencyProperty.RegisterAttached(
            "Accent", typeof(Geometry), typeof(Glyph), new FrameworkPropertyMetadata(null));
        public static readonly DependencyProperty SolidProperty = DependencyProperty.RegisterAttached(
            "Solid", typeof(Geometry), typeof(Glyph), new FrameworkPropertyMetadata(null));
        public static readonly DependencyProperty SortProperty = DependencyProperty.RegisterAttached(
            "Sort", typeof(string), typeof(Glyph), new FrameworkPropertyMetadata(null));

        public static Geometry GetLine(DependencyObject target) { return (Geometry)target.GetValue(LineProperty); }
        public static void SetLine(DependencyObject target, Geometry value) { target.SetValue(LineProperty, value); }
        public static Geometry GetAccent(DependencyObject target) { return (Geometry)target.GetValue(AccentProperty); }
        public static void SetAccent(DependencyObject target, Geometry value) { target.SetValue(AccentProperty, value); }
        public static Geometry GetSolid(DependencyObject target) { return (Geometry)target.GetValue(SolidProperty); }
        public static void SetSolid(DependencyObject target, Geometry value) { target.SetValue(SolidProperty, value); }
        public static string GetSort(DependencyObject target) { return (string)target.GetValue(SortProperty); }
        public static void SetSort(DependencyObject target, string value) { target.SetValue(SortProperty, value); }
    }

    internal static class Theme
    {
        internal static ThemeMode Mode;
        internal static bool Dark;
        internal static bool HighContrast;
        internal static event EventHandler Changed;
        private static Application application;
        private static BitmapSource logoBlack, logoWhite;
        private static Color chrome, text;

        internal static void Load(Application app)
        {
            application = app;
            app.Resources.MergedDictionaries.Add(Load<ResourceDictionary>("Theme.xaml"));
            logoBlack = Crop(LoadBitmap("LogoBlack.png"));
            logoWhite = Crop(LoadBitmap("LogoWhite.png"));
            SystemEvents.UserPreferenceChanged += (sender, args) => {
                if (Mode == ThemeMode.System && (args.Category == UserPreferenceCategory.General
                    || args.Category == UserPreferenceCategory.Accessibility || args.Category == UserPreferenceCategory.Color))
                    app.Dispatcher.BeginInvoke(new Action(() => Apply(Mode)));
            };
        }

        internal static BitmapSource Logo { get { return Dark ? logoWhite : logoBlack; } }
        internal static BitmapSource LogoFor(bool dark) { return dark ? logoWhite : logoBlack; }

        /// <summary>Loads embedded XAML. The installer shares these files under another assembly name.</summary>
        internal static T Load<T>(string resource) where T : class
        {
            Assembly assembly = Assembly.GetExecutingAssembly();
            string text;
            using (Stream stream = assembly.GetManifestResourceStream(resource))
            using (var reader = new StreamReader(stream, Encoding.UTF8))
                text = reader.ReadToEnd();
            text = text.Replace("assembly=HoloStudio\"", "assembly=" + assembly.GetName().Name + "\"");
            var result = (T)XamlReader.Parse(L.Xaml(text));
            L.Apply(result);
            return result;
        }

        /// <summary>Raised for every window loaded from XAML; the screenshot mode uses it to capture dialogs.</summary>
        internal static event Action<string, Window> WindowCreated;

        internal static Window LoadWindow(string resource)
        {
            var window = Load<Window>(resource);
            window.SourceInitialized += (sender, args) => ApplyTitleBar(window);
            if (WindowCreated != null)
                WindowCreated(resource, window);
            return window;
        }

        internal static void Apply(ThemeMode mode)
        {
            Mode = mode;
            HighContrast = mode == ThemeMode.System && SystemParameters.HighContrast;
            Dark = HighContrast ? IsDarkColor(SystemColors.WindowColor)
                : mode == ThemeMode.Dark || (mode == ThemeMode.System && SystemPrefersDark());
            Dictionary<string, Color> palette = HighContrast ? Contrast() : Dark ? DarkPalette() : LightPalette();
            foreach (KeyValuePair<string, Color> pair in palette) {
                var brush = new SolidColorBrush(pair.Value);
                brush.Freeze();
                application.Resources[pair.Key] = brush;
            }
            application.Resources["B.MeterFill"] = MeterBrush(palette, "B.Accent", "B.MeterStart", "B.MeterEnd");
            application.Resources["B.MeterDone"] = MeterBrush(palette, "B.Success", "B.MeterDoneStart", "B.MeterDoneEnd");
            chrome = palette["B.Chrome"];
            text = palette["B.Text"];
            application.Resources["I.Logo"] = Logo;
            foreach (Window window in application.Windows)
                ApplyTitleBar(window);
            if (Changed != null)
                Changed(null, EventArgs.Empty);
        }

        internal static object Resource(string key)
        {
            return application.FindResource(key);
        }

        internal static Brush Brush(string key)
        {
            return (Brush)application.FindResource(key);
        }

        private static bool SystemPrefersDark()
        {
            try {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(
                    @"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")) {
                    object value = key == null ? null : key.GetValue("AppsUseLightTheme");
                    return value is int && (int)value == 0;
                }
            } catch (System.Security.SecurityException) { return false; }
        }

        private static bool IsDarkColor(Color color)
        {
            return 0.2126 * color.R + 0.7152 * color.G + 0.0722 * color.B < 128;
        }

        [DllImport("dwmapi.dll")]
        private static extern int DwmSetWindowAttribute(IntPtr window, int attribute, ref int value, int size);

        internal static void ApplyTitleBar(Window window)
        {
            IntPtr handle = new WindowInteropHelper(window).Handle;
            if (handle == IntPtr.Zero)
                return;
            int dark = Dark ? 1 : 0;
            try {
                if (DwmSetWindowAttribute(handle, 20, ref dark, 4) != 0)
                    DwmSetWindowAttribute(handle, 19, ref dark, 4);
                // Windows 11 caption colors; older systems reject them and keep the default frame.
                int caption = HighContrast ? unchecked((int)0xFFFFFFFF) : ColorRef(chrome);
                int captionText = HighContrast ? unchecked((int)0xFFFFFFFF) : ColorRef(text);
                DwmSetWindowAttribute(handle, 35, ref caption, 4);
                DwmSetWindowAttribute(handle, 36, ref captionText, 4);
            } catch (DllNotFoundException) { }
            catch (EntryPointNotFoundException) { }
        }

        private static int ColorRef(Color color)
        {
            return color.R | (color.G << 8) | (color.B << 16);
        }

        private static BitmapSource LoadBitmap(string resource)
        {
            var bitmap = new BitmapImage();
            using (Stream stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(resource)) {
                bitmap.BeginInit();
                bitmap.CacheOption = BitmapCacheOption.OnLoad;
                bitmap.StreamSource = stream;
                bitmap.EndInit();
            }
            bitmap.Freeze();
            return bitmap;
        }

        // The logo files have wide transparent margins; keep only the drawn mark plus a small border.
        private static BitmapSource Crop(BitmapSource source)
        {
            var converted = new FormatConvertedBitmap(source, PixelFormats.Bgra32, null, 0);
            int width = converted.PixelWidth, height = converted.PixelHeight, stride = width * 4;
            var pixels = new byte[stride * height];
            converted.CopyPixels(pixels, stride, 0);
            int left = width, top = height, right = -1, bottom = -1;
            for (int y = 0; y < height; y++)
                for (int x = 0; x < width; x++)
                    if (pixels[y * stride + x * 4 + 3] > 16) {
                        left = Math.Min(left, x); right = Math.Max(right, x);
                        top = Math.Min(top, y); bottom = Math.Max(bottom, y);
                    }
            if (right < left)
                return source;
            int side = Math.Max(right - left, bottom - top) + 1;
            int margin = side / 14;
            side += 2 * margin;
            int x0 = (left + right + 1) / 2 - side / 2, y0 = (top + bottom + 1) / 2 - side / 2;
            var square = new byte[side * side * 4];
            for (int y = 0; y < side; y++)
                for (int x = 0; x < side; x++) {
                    int sx = x0 + x, sy = y0 + y;
                    if (sx >= 0 && sy >= 0 && sx < width && sy < height)
                        Buffer.BlockCopy(pixels, sy * stride + sx * 4, square, (y * side + x) * 4, 4);
                }
            BitmapSource cropped = BitmapSource.Create(side, side, 96, 96, PixelFormats.Bgra32, null, square, side * 4);
            cropped.Freeze();
            return cropped;
        }

        /// <summary>The progress fill: a gradient that brightens toward the head, or a plain color in high contrast.</summary>
        private static Brush MeterBrush(Dictionary<string, Color> palette, string plain, string start, string end)
        {
            Brush brush;
            if (palette.ContainsKey(start))
                brush = new LinearGradientBrush(palette[start], palette[end], new Point(0, 0), new Point(1, 0));
            else
                brush = new SolidColorBrush(palette[plain]);
            brush.Freeze();
            return brush;
        }

        private static Color Hex(string value)
        {
            return (Color)ColorConverter.ConvertFromString(value);
        }

        private static Dictionary<string, Color> LightPalette()
        {
            return Palette(new[] {
                "B.Window", "#EDF0F3", "B.Chrome", "#F8F9FB", "B.Surface", "#FFFFFF", "B.SurfaceAlt", "#F4F6F8",
                "B.Raised", "#FFFFFF", "B.Border", "#DFE3E8", "B.Control", "#FFFFFF", "B.ControlHover", "#F2F4F6",
                "B.ControlPressed", "#E6E9ED", "B.ControlBorder", "#CDD2D9", "B.ControlBorderHover", "#AEB5BF",
                "B.ControlBorderStrong", "#8B939E", "B.Input", "#FFFFFF", "B.Text", "#1A1E23", "B.TextMuted", "#5C6470",
                "B.TextFaint", "#8E96A1", "B.Icon", "#2A2F35", "B.Accent", "#0E7C78", "B.AccentHover", "#0B6B68",
                "B.AccentPressed", "#095A57", "B.AccentSoft", "#DDF0EF", "B.AccentText", "#0B6B68", "B.OnAccent", "#FFFFFF",
                "B.Hover", "#EDF1F4", "B.Pressed", "#E2E7EB", "B.Selection", "#D2ECEA", "B.SelectionInactive", "#E6EAEE",
                "B.SelectionText", "#1A1E23", "B.Scroll", "#C3C9D1", "B.ScrollHover", "#9AA2AD", "B.Track", "#E1E5EA",
                "B.Success", "#1A7F37", "B.SuccessSoft", "#E3F5E8", "B.Warning", "#9A6700", "B.WarningSoft", "#FFF4D6",
                "B.Danger", "#C9252D", "B.DangerSoft", "#FDE7E8", "B.Overlay", "#E6F8F9FB",
                "B.MeterStart", "#0A6663", "B.MeterEnd", "#1DB8AA", "B.MeterDoneStart", "#16702F", "B.MeterDoneEnd", "#36C266"
            });
        }

        private static Dictionary<string, Color> DarkPalette()
        {
            return Palette(new[] {
                "B.Window", "#121417", "B.Chrome", "#1A1D21", "B.Surface", "#1C1F24", "B.SurfaceAlt", "#22262C",
                "B.Raised", "#24282E", "B.Border", "#2D3239", "B.Control", "#2A2F36", "B.ControlHover", "#323840",
                "B.ControlPressed", "#3A4149", "B.ControlBorder", "#3A4048", "B.ControlBorderHover", "#505864",
                "B.ControlBorderStrong", "#6B7480", "B.Input", "#16191D", "B.Text", "#E7EAEE", "B.TextMuted", "#A0A8B3",
                "B.TextFaint", "#6F7782", "B.Icon", "#D3D8DE", "B.Accent", "#3CC6BF", "B.AccentHover", "#5AD3CD",
                "B.AccentPressed", "#2DAAA4", "B.AccentSoft", "#173634", "B.AccentText", "#5AD3CD", "B.OnAccent", "#071C1B",
                "B.Hover", "#252A30", "B.Pressed", "#2D333A", "B.Selection", "#1D403E", "B.SelectionInactive", "#2A2F35",
                "B.SelectionText", "#E7EAEE", "B.Scroll", "#434A54", "B.ScrollHover", "#5B6470", "B.Track", "#2D3239",
                "B.Success", "#3FB950", "B.SuccessSoft", "#16301E", "B.Warning", "#D29922", "B.WarningSoft", "#33280F",
                "B.Danger", "#F85149", "B.DangerSoft", "#3A1A1A", "B.Overlay", "#E6121417",
                "B.MeterStart", "#1F9C96", "B.MeterEnd", "#7FE6DE", "B.MeterDoneStart", "#2C9A44", "B.MeterDoneEnd", "#7EE69A"
            });
        }

        private static Dictionary<string, Color> Contrast()
        {
            Color window = SystemColors.WindowColor, ink = SystemColors.WindowTextColor;
            Color highlight = SystemColors.HighlightColor, onHighlight = SystemColors.HighlightTextColor;
            var palette = new Dictionary<string, Color>();
            foreach (string key in new[] { "B.Window", "B.Surface", "B.SurfaceAlt", "B.Raised", "B.Input", "B.Hover",
                "B.Pressed", "B.ControlHover", "B.ControlPressed", "B.AccentSoft", "B.SuccessSoft", "B.WarningSoft",
                "B.DangerSoft", "B.Overlay", "B.Track" })
                palette[key] = window;
            foreach (string key in new[] { "B.Border", "B.ControlBorder", "B.ControlBorderStrong", "B.Text", "B.TextMuted",
                "B.Icon", "B.Scroll", "B.Success", "B.Warning", "B.Danger" })
                palette[key] = ink;
            foreach (string key in new[] { "B.Accent", "B.AccentHover", "B.AccentPressed", "B.ControlBorderHover",
                "B.Selection", "B.SelectionInactive", "B.ScrollHover" })
                palette[key] = highlight;
            palette["B.Chrome"] = SystemColors.ControlColor;
            palette["B.Control"] = SystemColors.ControlColor;
            palette["B.TextFaint"] = SystemColors.GrayTextColor;
            palette["B.AccentText"] = SystemColors.HotTrackColor;
            palette["B.OnAccent"] = onHighlight;
            palette["B.SelectionText"] = onHighlight;
            return palette;
        }

        private static Dictionary<string, Color> Palette(string[] pairs)
        {
            var palette = new Dictionary<string, Color>();
            for (int i = 0; i < pairs.Length; i += 2)
                palette[pairs[i]] = Hex(pairs[i + 1]);
            return palette;
        }

        /// <summary>A small menu icon in the HOLO line style.</summary>
        internal static UIElement MenuGlyph(string line, string accent)
        {
            var canvas = new Canvas { Width = 24, Height = 24 };
            if (line != null)
                canvas.Children.Add(new System.Windows.Shapes.Path {
                    Data = (Geometry)Resource(line), Style = (Style)Resource("IconLine"), StrokeThickness = 2
                });
            if (accent != null)
                canvas.Children.Add(new System.Windows.Shapes.Path {
                    Data = (Geometry)Resource(accent), Style = (Style)Resource("IconAccent"), StrokeThickness = 2
                });
            return new Viewbox { Width = 16, Height = 16, Child = canvas };
        }
    }

    internal static class Paths
    {
        internal static string Data
        {
            get {
                return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "HOLO Studio");
            }
        }

        internal static string Dictionaries { get { return Path.Combine(Data, "Dictionaries"); } }

        /// <summary>Archive readers always receive the user dictionary cache.</summary>
        internal static string[] Reader(params string[] args)
        {
            var result = new List<string>(args);
            result.Add("--dict-dir");
            result.Add(Dictionaries);
            return result.ToArray();
        }
    }

    internal sealed class Settings
    {
        internal ThemeMode ThemeChoice = ThemeMode.System;
        internal int Scale = 100;
        internal bool ShowTree = true;
        internal bool ShowDetails = true;
        internal bool MountOnOpen;
        /// <summary>Look for a new release on GitHub when the Studio opens, at most once a day.</summary>
        internal bool CheckUpdates = true;
        internal long LastUpdateCheck;
        /// <summary>The release already announced, so the question appears once per version.</summary>
        internal string NotifiedUpdate = "";
        internal bool Maximized;
        internal double Width, Height;
        internal readonly List<string> Recent = new List<string>();
        internal bool Persist = true;

        private static string File { get { return Path.Combine(Paths.Data, "studio.ini"); } }

        internal static Settings Load()
        {
            var settings = new Settings();
            try {
                if (!System.IO.File.Exists(File))
                    return settings;
                foreach (string line in System.IO.File.ReadAllLines(File, Encoding.UTF8)) {
                    int split = line.IndexOf('=');
                    if (split <= 0)
                        continue;
                    string key = line.Substring(0, split), value = line.Substring(split + 1);
                    double number;
                    switch (key) {
                        case "theme":
                            settings.ThemeChoice = value == "light" ? ThemeMode.Light : value == "dark" ? ThemeMode.Dark : ThemeMode.System;
                            break;
                        case "scale":
                            settings.Scale = value == "125" ? 125 : value == "150" ? 150 : 100;
                            break;
                        case "tree": settings.ShowTree = value != "0"; break;
                        case "details": settings.ShowDetails = value != "0"; break;
                        case "mountOnOpen": settings.MountOnOpen = value == "1"; break;
                        case "checkUpdates": settings.CheckUpdates = value != "0"; break;
                        case "lastUpdateCheck":
                            long ticks;
                            if (long.TryParse(value, NumberStyles.None, CultureInfo.InvariantCulture, out ticks))
                                settings.LastUpdateCheck = ticks;
                            break;
                        case "notifiedUpdate": settings.NotifiedUpdate = value; break;
                        case "maximized": settings.Maximized = value == "1"; break;
                        case "width":
                            if (double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out number))
                                settings.Width = number;
                            break;
                        case "height":
                            if (double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out number))
                                settings.Height = number;
                            break;
                        case "recent":
                            if (settings.Recent.Count < 8 && value.Length > 0)
                                settings.Recent.Add(value);
                            break;
                    }
                }
            } catch (IOException) { } catch (UnauthorizedAccessException) { }
            return settings;
        }

        internal void Save()
        {
            if (!Persist)
                return;
            var lines = new List<string> {
                "theme=" + (ThemeChoice == ThemeMode.Light ? "light" : ThemeChoice == ThemeMode.Dark ? "dark" : "system"),
                "scale=" + Scale.ToString(CultureInfo.InvariantCulture),
                "tree=" + (ShowTree ? "1" : "0"),
                "details=" + (ShowDetails ? "1" : "0"),
                "mountOnOpen=" + (MountOnOpen ? "1" : "0"),
                "checkUpdates=" + (CheckUpdates ? "1" : "0"),
                "lastUpdateCheck=" + LastUpdateCheck.ToString(CultureInfo.InvariantCulture),
                "notifiedUpdate=" + NotifiedUpdate,
                "maximized=" + (Maximized ? "1" : "0"),
                "width=" + Width.ToString(CultureInfo.InvariantCulture),
                "height=" + Height.ToString(CultureInfo.InvariantCulture)
            };
            foreach (string path in Recent)
                lines.Add("recent=" + path);
            try {
                Directory.CreateDirectory(Paths.Data);
                System.IO.File.WriteAllLines(File, lines, new UTF8Encoding(false));
            } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }

        internal void Remember(string archive)
        {
            Recent.RemoveAll(path => string.Equals(path, archive, StringComparison.OrdinalIgnoreCase));
            Recent.Insert(0, archive);
            if (Recent.Count > 8)
                Recent.RemoveRange(8, Recent.Count - 8);
            Save();
        }
    }

    internal static class Format
    {
        /// <summary>Numbers follow the chosen language.</summary>
        internal static CultureInfo Culture { get { return L.Culture; } }

        internal static string Bytes(ulong bytes)
        {
            if (bytes < 1024)
                return L.N((long)bytes, "{0} byte", "{0} bytes");
            string[] units = { "KB", "MB", "GB", "TB" };
            double value = bytes;
            int unit = -1;
            while (value >= 1024 && unit < units.Length - 1) {
                value /= 1024;
                unit++;
            }
            return value.ToString(value < 10 ? "0.0" : "0", Culture) + " " + units[unit];
        }

        internal static string Exact(ulong bytes)
        {
            return bytes < long.MaxValue ? L.N((long)bytes, "{0} byte", "{0} bytes") : bytes.ToString("N0", Culture) + " bytes";
        }

        internal static string Percent(ulong part, ulong whole)
        {
            if (whole == 0)
                return "—";
            return ((double)part / whole).ToString("0%", Culture);
        }

        internal static string Count(int count, string singular, string plural)
        {
            // The catalog keys are "{0} arquivo" and "{0} arquivos", so each language orders number and word.
            return L.N(count, "{0} " + singular, "{0} " + plural);
        }
    }
}
