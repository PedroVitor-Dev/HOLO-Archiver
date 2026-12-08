using System;
using System.Collections.Generic;
using System.Globalization;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;
using System.Windows.Media.Animation;

namespace HoloStudio
{
    /// <summary>
    /// Drives a ProgressBar styled "Meter" from engine progress: the value glides to each report while the fill
    /// rolls its stripes, a band of light sweeps across it and its head glows. Next to it go the percentage and a
    /// line with sizes, files, speed and remaining time. Motion stops when Windows asks for fewer animations,
    /// and high contrast keeps only a plain fill.
    /// </summary>
    internal sealed class ProgressMeter
    {
        private const double Scale = 1000;
        private readonly ProgressBar bar;
        private readonly TextBlock percent, stats;
        private readonly IProgress<EngineProgress> reporter;
        private readonly bool motion, plain;
        private DateTime started, sampled;
        private ulong sampledBytes;
        private double speed;
        private EngineProgress last;
        private bool done;

        internal ProgressMeter(ProgressBar bar, TextBlock percent, TextBlock stats)
        {
            this.bar = bar;
            this.percent = percent;
            this.stats = stats;
            plain = SystemParameters.HighContrast;
            motion = SystemParameters.ClientAreaAnimation && !plain;
            reporter = new Relay(this);
            bar.Minimum = 0;
            bar.Maximum = Scale;
            bar.ApplyTemplate();
            Effects();
            Reset(null);
        }

        /// <summary>Reports come from a process that reads another format: its bytes are archive bytes read.</summary>
        internal bool ArchiveBytes { get; set; }

        /// <summary>Pass this to the engine; every report is applied on the meter's own UI thread.</summary>
        internal IProgress<EngineProgress> Reporter { get { return reporter; } }

        /// <summary>Back to an empty, waiting meter. The note shows until the first report, if any.</summary>
        internal void Reset(string note)
        {
            done = false;
            last = null;
            speed = 0;
            started = sampled = DateTime.UtcNow;
            sampledBytes = 0;
            bar.BeginAnimation(RangeBase.ValueProperty, null);
            bar.Value = 0;
            bar.IsIndeterminate = true;
            bar.SetResourceReference(Control.ForegroundProperty, "B.MeterFill");
            percent.ClearValue(TextBlock.ForegroundProperty);
            percent.Text = "";
            stats.Text = note ?? "";
            Fade("Stripes", 1);
            Fade("Head", 1);
            if (motion)
                Breathe();
        }

        /// <summary>
        /// Moves reports to the meter's dispatcher. Progress&lt;T&gt; would capture whatever context exists when it is
        /// created, and the main window builds its meter before the dispatcher runs.
        /// </summary>
        private sealed class Relay : IProgress<EngineProgress>
        {
            private readonly ProgressMeter meter;

            internal Relay(ProgressMeter meter)
            {
                this.meter = meter;
            }

            public void Report(EngineProgress value)
            {
                if (meter.bar.Dispatcher.CheckAccess())
                    meter.Report(value);
                else
                    meter.bar.Dispatcher.BeginInvoke(new Action(() => meter.Report(value)));
            }
        }

        private void Report(EngineProgress progress)
        {
            if (done)
                return;
            last = progress;
            DateTime now = DateTime.UtcNow;
            if (progress.TotalBytes == 0) {
                bar.IsIndeterminate = true;
                percent.Text = "";
                stats.Text = Describe(progress, now);
                return;
            }
            bar.IsIndeterminate = false;
            double fraction = Math.Min(1, (double)progress.DoneBytes / progress.TotalBytes);
            MoveTo(fraction * Scale, 320);
            percent.Text = ((int)Math.Floor(fraction * 100)).ToString(CultureInfo.InvariantCulture) + "%";
            Sample(progress.DoneBytes, now);
            stats.Text = Describe(progress, now);
        }

        /// <summary>Shows the finished state; awaiting the result keeps it on screen for a moment.</summary>
        internal Task Complete()
        {
            if (done)
                return Task.FromResult(0);
            done = true;
            bar.IsIndeterminate = false;
            MoveTo(Scale, 260);
            percent.Text = "100%";
            percent.SetResourceReference(TextBlock.ForegroundProperty, "B.Success");
            bar.SetResourceReference(Control.ForegroundProperty, "B.MeterDone");
            var parts = new List<string> { L.T("Concluído") };
            if (last != null && last.TotalBytes > 0 && !ArchiveBytes)
                parts.Add(Format.Bytes(last.TotalBytes));
            ulong files = last == null ? 0 : Math.Max(last.DoneFiles, last.TotalFiles);
            if (files > 0)
                parts.Add(Count(files, "arquivo", "arquivos"));
            parts.Add(Elapsed((DateTime.UtcNow - started).TotalSeconds));
            stats.Text = string.Join(" · ", parts);
            Fade("Stripes", 0);
            Fade("Head", 0);
            return Task.Delay(motion ? 900 : 450);
        }

        private void MoveTo(double value, int milliseconds)
        {
            if (!motion) {
                bar.BeginAnimation(RangeBase.ValueProperty, null);
                bar.Value = value;
                return;
            }
            var glide = new DoubleAnimation(value, TimeSpan.FromMilliseconds(milliseconds)) {
                EasingFunction = new QuadraticEase { EasingMode = EasingMode.EaseOut }
            };
            bar.BeginAnimation(RangeBase.ValueProperty, glide, HandoffBehavior.SnapshotAndReplace);
        }

        private void Sample(ulong bytes, DateTime now)
        {
            double seconds = (now - sampled).TotalSeconds;
            if (seconds < 0.25 || bytes < sampledBytes)
                return;
            double current = (bytes - sampledBytes) / seconds;
            speed = speed == 0 ? current : speed * 0.7 + current * 0.3;
            sampled = now;
            sampledBytes = bytes;
        }

        private string Describe(EngineProgress progress, DateTime now)
        {
            var parts = new List<string>();
            if (progress.TotalBytes > 0)
                parts.Add(L.F(ArchiveBytes ? "{0} de {1} lidos" : "{0} de {1}", Format.Bytes(progress.DoneBytes),
                    Format.Bytes(progress.TotalBytes)));
            if (progress.TotalFiles > 0)
                parts.Add(L.F("{0} de {1}", progress.DoneFiles.ToString("N0", Format.Culture),
                    Count(progress.TotalFiles, "arquivo", "arquivos")));
            else if (progress.DoneFiles > 0)
                parts.Add(Count(progress.DoneFiles, "arquivo", "arquivos"));
            // Speed and time need a second of history to mean something.
            if (speed > 0 && (now - started).TotalSeconds >= 1) {
                parts.Add(Format.Bytes((ulong)speed) + "/s");
                if (progress.TotalBytes > progress.DoneBytes)
                    parts.Add(Remaining((progress.TotalBytes - progress.DoneBytes) / speed));
            }
            return parts.Count == 0 ? L.T("Preparando…") : string.Join(" · ", parts);
        }

        private static string Count(ulong count, string singular, string plural)
        {
            return L.N((long)count, "{0} " + singular, "{0} " + plural);
        }

        internal static string Remaining(double seconds)
        {
            if (seconds < 1)
                return L.T("falta menos de 1 s");
            int whole = (int)Math.Ceiling(seconds);
            if (whole < 60)
                return L.F(whole == 1 ? "falta {0}" : "faltam {0}", whole.ToString(CultureInfo.InvariantCulture) + " s");
            return L.F("faltam {0}", Duration(whole));
        }

        private static string Elapsed(double seconds)
        {
            return seconds < 1 ? L.T("em menos de 1 s") : L.F("em {0}", Duration((int)Math.Round(seconds)));
        }

        private static string Duration(int seconds)
        {
            if (seconds < 60)
                return seconds.ToString(CultureInfo.InvariantCulture) + " s";
            if (seconds < 3600) {
                int minutes = seconds / 60, rest = seconds % 60;
                return minutes.ToString(CultureInfo.InvariantCulture) + " min"
                    + (rest == 0 ? "" : " " + rest.ToString(CultureInfo.InvariantCulture) + " s");
            }
            int hours = seconds / 3600, remainder = seconds % 3600 / 60;
            return hours.ToString(CultureInfo.InvariantCulture) + " h"
                + (remainder == 0 ? "" : " " + remainder.ToString(CultureInfo.InvariantCulture) + " min");
        }

        private T Part<T>(string name) where T : class
        {
            return bar.Template == null ? null : bar.Template.FindName(name, bar) as T;
        }

        private void Fade(string name, double opacity)
        {
            var part = Part<UIElement>(name);
            if (part == null)
                return;
            if (!motion) {
                part.BeginAnimation(UIElement.OpacityProperty, null);
                part.Opacity = opacity;
                return;
            }
            part.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(opacity, TimeSpan.FromMilliseconds(380)));
        }

        /// <summary>The head of the fill breathes while work goes on.</summary>
        private void Breathe()
        {
            var head = Part<UIElement>("Head");
            if (head != null)
                head.BeginAnimation(UIElement.OpacityProperty, new DoubleAnimation(0.55, 1, TimeSpan.FromSeconds(0.9)) {
                    AutoReverse = true, RepeatBehavior = RepeatBehavior.Forever
                });
        }

        /// <summary>Gives this meter its own animated brushes, so meters on screen never share one clock.</summary>
        private void Effects()
        {
            Border stripes = Part<Border>("Stripes"), shine = Part<Border>("Shine");
            if (plain || !motion) {
                foreach (string name in new[] { "Stripes", "Shine", "Head", "Glow", "Gloss" }) {
                    var part = Part<UIElement>(name);
                    if (part != null && (plain || name == "Stripes" || name == "Shine" || name == "Head"))
                        part.Visibility = Visibility.Collapsed;
                }
                return;
            }
            if (stripes != null) {
                // Diagonal stripes 45° apart; a shift of 16 px along x repeats the pattern, so it rolls forever.
                var stripeBrush = new LinearGradientBrush {
                    MappingMode = BrushMappingMode.Absolute, StartPoint = new Point(0, 0), EndPoint = new Point(8, 8),
                    SpreadMethod = GradientSpreadMethod.Repeat
                };
                Color ink = Color.FromArgb(52, 255, 255, 255), clear = Color.FromArgb(0, 255, 255, 255);
                stripeBrush.GradientStops.Add(new GradientStop(ink, 0));
                stripeBrush.GradientStops.Add(new GradientStop(ink, 0.5));
                stripeBrush.GradientStops.Add(new GradientStop(clear, 0.5));
                stripeBrush.GradientStops.Add(new GradientStop(clear, 1));
                var roll = new TranslateTransform();
                stripeBrush.Transform = roll;
                stripes.Background = stripeBrush;
                roll.BeginAnimation(TranslateTransform.XProperty, new DoubleAnimation(0, 16, TimeSpan.FromSeconds(0.65)) {
                    RepeatBehavior = RepeatBehavior.Forever
                });
            }
            if (shine != null) {
                var shineBrush = new LinearGradientBrush { StartPoint = new Point(0, 0), EndPoint = new Point(1, 0) };
                shineBrush.GradientStops.Add(new GradientStop(Color.FromArgb(0, 255, 255, 255), 0.30));
                shineBrush.GradientStops.Add(new GradientStop(Color.FromArgb(120, 255, 255, 255), 0.5));
                shineBrush.GradientStops.Add(new GradientStop(Color.FromArgb(0, 255, 255, 255), 0.70));
                var sweep = new TranslateTransform(-1.2, 0);
                shineBrush.RelativeTransform = sweep;
                shine.Background = shineBrush;
                var pass = new DoubleAnimationUsingKeyFrames { Duration = TimeSpan.FromSeconds(2.6), RepeatBehavior = RepeatBehavior.Forever };
                pass.KeyFrames.Add(new LinearDoubleKeyFrame(-1.2, KeyTime.FromTimeSpan(TimeSpan.Zero)));
                pass.KeyFrames.Add(new EasingDoubleKeyFrame(1.2, KeyTime.FromTimeSpan(TimeSpan.FromSeconds(1.5)),
                    new SineEase { EasingMode = EasingMode.EaseInOut }));
                pass.KeyFrames.Add(new LinearDoubleKeyFrame(1.2, KeyTime.FromTimeSpan(TimeSpan.FromSeconds(2.6))));
                sweep.BeginAnimation(TranslateTransform.XProperty, pass);
            }
        }
    }

    /// <summary>
    /// Turns the reports of one engine run per entry into a single meter over a selection. HOLO entries add the
    /// bytes restored so far; other formats report archive bytes read, so they advance only between entries.
    /// </summary>
    internal sealed class SelectionProgress : IProgress<EngineProgress>
    {
        private readonly IProgress<EngineProgress> target;
        private readonly ulong totalBytes, totalFiles;
        private readonly bool restoredBytes;
        private ulong doneBytes, doneFiles;

        internal SelectionProgress(IProgress<EngineProgress> target, ulong totalBytes, ulong totalFiles, bool restoredBytes)
        {
            this.target = target;
            this.totalBytes = totalBytes;
            this.totalFiles = totalFiles;
            this.restoredBytes = restoredBytes;
            Publish(0);
        }

        public void Report(EngineProgress value)
        {
            if (restoredBytes)
                Publish(value.DoneBytes);
        }

        internal void Finished(ulong size)
        {
            doneBytes += size;
            doneFiles++;
            Publish(0);
        }

        private void Publish(ulong current)
        {
            target.Report(new EngineProgress {
                DoneBytes = Math.Min(totalBytes, doneBytes + current), TotalBytes = totalBytes,
                DoneFiles = doneFiles, TotalFiles = totalFiles
            });
        }
    }
}
