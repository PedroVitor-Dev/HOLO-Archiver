using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Text;

namespace HoloStudio
{
    // Runs during export, before the launcher exists. Its only inputs are the
    // selected local artwork or a frame decoded by the GBA runtime.
    internal static class GbaArtwork
    {
        private static int Main(string[] args)
        {
            try {
                using (var art = Read(args[0])) {
                    if (art != null) art.Save("cover.png", ImageFormat.Png);
                    WriteIcon(art);
                }
                return 0;
            } catch (Exception error) {
                Console.Error.WriteLine("Arte GBA: " + error.Message);
                return 1;
            }
        }

        private static Bitmap Read(string mode)
        {
            if (mode == "default") return null;
            if (mode == "capture") return ReadCapture();
            using (var file = File.OpenRead("chosen-image")) {
                using (var image = Image.FromStream(file, true, true)) {
                    if (image.RawFormat.Guid != ImageFormat.Png.Guid && image.RawFormat.Guid != ImageFormat.Jpeg.Guid)
                        throw new IOException("Escolha uma imagem PNG ou JPEG.");
                    if (image.Width < 16 || image.Height < 16 || image.Width > 4096 || image.Height > 4096)
                        throw new IOException("Use uma imagem com 16 a 4096 pixels em cada lado.");
                    double scale = Math.Min(1.0, 960.0 / Math.Max(image.Width, image.Height));
                    var output = new Bitmap((int)Math.Round(image.Width * scale), (int)Math.Round(image.Height * scale));
                    using (var paint = Graphics.FromImage(output)) {
                        paint.InterpolationMode = InterpolationMode.HighQualityBicubic;
                        paint.DrawImage(image, 0, 0, output.Width, output.Height);
                    }
                    return output;
                }
            }
        }

        private static Bitmap ReadCapture()
        {
            const int width = 240, height = 160;
            var header = Encoding.ASCII.GetBytes("P6\n240 160\n255\n");
            if (new FileInfo("frame.ppm").Length != header.Length + width * height * 3) return null;
            var pixels = File.ReadAllBytes("frame.ppm");
            if (!pixels.Take(header.Length).SequenceEqual(header)) return null;
            var coarse = new HashSet<int>();
            for (int i = header.Length; i < pixels.Length; i += 3)
                coarse.Add((pixels[i] >> 5) << 6 | (pixels[i + 1] >> 5) << 3 | pixels[i + 2] >> 5);
            if (coarse.Count < 8) return null;
            var output = new Bitmap(width, height);
            int offset = header.Length;
            for (int y = 0; y < height; y++)
                for (int x = 0; x < width; x++, offset += 3)
                    output.SetPixel(x, y, Color.FromArgb(pixels[offset], pixels[offset + 1], pixels[offset + 2]));
            return output;
        }

        private static byte[] IconFrame(Bitmap art, int edge)
        {
            using (var frame = new Bitmap(edge, edge, PixelFormat.Format32bppArgb))
            using (var paint = Graphics.FromImage(frame))
            using (var memory = new MemoryStream()) {
                paint.Clear(Color.FromArgb(30, 25, 54));
                paint.SmoothingMode = SmoothingMode.AntiAlias;
                paint.InterpolationMode = InterpolationMode.HighQualityBicubic;
                if (art != null) {
                    float margin = Math.Max(1, edge * .05f);
                    float scale = (edge - 2 * margin) / Math.Max(art.Width, art.Height);
                    float width = art.Width * scale, height = art.Height * scale;
                    paint.DrawImage(art, new RectangleF((edge - width) / 2, (edge - height) / 2, width, height));
                } else {
                    using (var shell = new SolidBrush(Color.FromArgb(170, 150, 251)))
                    using (var screen = new SolidBrush(Color.FromArgb(36, 33, 63)))
                    using (var pixels = new SolidBrush(Color.FromArgb(105, 220, 188))) {
                        paint.FillRectangle(shell, edge * .14f, edge * .25f, edge * .72f, edge * .51f);
                        paint.FillRectangle(screen, edge * .33f, edge * .33f, edge * .34f, edge * .32f);
                        paint.FillRectangle(pixels, edge * .40f, edge * .41f, edge * .20f, edge * .15f);
                    }
                }
                frame.Save(memory, ImageFormat.Png);
                return memory.ToArray();
            }
        }

        private static void WriteIcon(Bitmap art)
        {
            int[] sizes = { 16, 24, 32, 48, 64, 128, 256 };
            byte[][] frames = sizes.Select(size => IconFrame(art, size)).ToArray();
            using (var writer = new BinaryWriter(File.Create("game.ico"))) {
                writer.Write((ushort)0);
                writer.Write((ushort)1);
                writer.Write((ushort)frames.Length);
                int offset = 6 + 16 * frames.Length;
                for (int i = 0; i < frames.Length; i++) {
                    writer.Write((byte)(sizes[i] & 255));
                    writer.Write((byte)(sizes[i] & 255));
                    writer.Write((ushort)0);
                    writer.Write((ushort)1);
                    writer.Write((ushort)32);
                    writer.Write(frames[i].Length);
                    writer.Write(offset);
                    offset += frames[i].Length;
                }
                foreach (var frame in frames) writer.Write(frame);
            }
        }
    }
}
