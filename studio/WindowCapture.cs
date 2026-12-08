using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace HoloStudio
{
    /// <summary>Saves a window as PNG for the documentation screenshots, title bar included.</summary>
    internal static class WindowCapture
    {
#pragma warning disable 0649
        [StructLayout(LayoutKind.Sequential)]
        private struct Bounds
        {
            public int Left, Top, Right, Bottom;
        }
#pragma warning restore 0649

        [DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr window, out Bounds bounds);
        [DllImport("dwmapi.dll")] private static extern int DwmGetWindowAttribute(IntPtr window, int attribute, out Bounds bounds, int size);
        [DllImport("user32.dll")] private static extern IntPtr GetWindowDC(IntPtr window);
        [DllImport("user32.dll")] private static extern int ReleaseDC(IntPtr window, IntPtr context);
        [DllImport("user32.dll")] private static extern bool PrintWindow(IntPtr window, IntPtr context, uint flags);
        [DllImport("gdi32.dll")] private static extern IntPtr CreateCompatibleDC(IntPtr context);
        [DllImport("gdi32.dll")] private static extern IntPtr CreateCompatibleBitmap(IntPtr context, int width, int height);
        [DllImport("gdi32.dll")] private static extern IntPtr SelectObject(IntPtr context, IntPtr item);
        [DllImport("gdi32.dll")] private static extern bool DeleteObject(IntPtr item);
        [DllImport("gdi32.dll")] private static extern bool DeleteDC(IntPtr context);

        /// <summary>Captures the whole window, title bar included, without showing it on screen.</summary>
        internal static void Save(Window window, string output)
        {
            IntPtr handle = new WindowInteropHelper(window).Handle;
            Bounds outer, frame;
            GetWindowRect(handle, out outer);
            if (DwmGetWindowAttribute(handle, 9, out frame, Marshal.SizeOf(typeof(Bounds))) != 0)
                frame = outer;
            int width = outer.Right - outer.Left, height = outer.Bottom - outer.Top;
            IntPtr screen = GetWindowDC(handle);
            IntPtr memory = CreateCompatibleDC(screen);
            IntPtr bitmap = CreateCompatibleBitmap(screen, width, height);
            IntPtr previous = SelectObject(memory, bitmap);
            BitmapSource image;
            try {
                if (!PrintWindow(handle, memory, 2))
                    throw new IOException("PrintWindow falhou.");
                SelectObject(memory, previous);
                image = Imaging.CreateBitmapSourceFromHBitmap(bitmap, IntPtr.Zero, Int32Rect.Empty, BitmapSizeOptions.FromEmptyOptions());
            } finally {
                DeleteObject(bitmap);
                DeleteDC(memory);
                ReleaseDC(handle, screen);
            }
            // A right-to-left window has a mirrored device context, so PrintWindow returns it flipped.
            bool mirrored = window.FlowDirection == FlowDirection.RightToLeft;
            var crop = new Int32Rect(mirrored ? outer.Right - frame.Right : frame.Left - outer.Left, frame.Top - outer.Top,
                Math.Min(frame.Right - frame.Left, width), Math.Min(frame.Bottom - frame.Top, height));
            BitmapSource cropped = new CroppedBitmap(image, crop);
            if (mirrored)
                cropped = new TransformedBitmap(cropped, new ScaleTransform(-1, 1));
            var encoder = new PngBitmapEncoder();
            encoder.Frames.Add(BitmapFrame.Create(new FormatConvertedBitmap(cropped, PixelFormats.Bgr24, null, 0)));
            using (FileStream stream = File.Create(output))
                encoder.Save(stream);
        }

        /// <summary>
        /// Renders the window's content through WPF, without the title bar. Unlike PrintWindow, this never returns
        /// an empty frame for a window that animates continuously off screen.
        /// </summary>
        internal static void SaveContent(Window window, string output)
        {
            var content = (FrameworkElement)window.Content;
            Thickness margin = content.Margin;
            double width = content.ActualWidth + margin.Left + margin.Right;
            double height = content.ActualHeight + margin.Top + margin.Bottom;
            var bitmap = new RenderTargetBitmap((int)Math.Ceiling(width), (int)Math.Ceiling(height), 96, 96, PixelFormats.Pbgra32);
            var frame = new DrawingVisual();
            using (DrawingContext context = frame.RenderOpen()) {
                context.DrawRectangle(window.Background, null, new Rect(0, 0, width, height));
                context.DrawRectangle(new VisualBrush(content), null,
                    new Rect(margin.Left, margin.Top, content.ActualWidth, content.ActualHeight));
            }
            bitmap.Render(frame);
            var encoder = new PngBitmapEncoder();
            encoder.Frames.Add(BitmapFrame.Create(bitmap));
            using (FileStream stream = File.Create(output))
                encoder.Save(stream);
        }

        /// <summary>Documentation hook: saves the first rendered window to the path, then closes it.</summary>
        internal static void SaveFirst(Window window, string output)
        {
            window.ContentRendered += async (sender, e) => {
                await System.Threading.Tasks.Task.Delay(600);
                Save(window, Path.GetFullPath(output));
                window.Close();
            };
        }
    }
}
