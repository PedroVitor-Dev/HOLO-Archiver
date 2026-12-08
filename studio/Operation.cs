using System;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;

namespace HoloStudio
{
    /// <summary>
    /// The floating card that follows an extraction to the end. It appears only when the work lasts past a moment,
    /// replaces the small busy indicator of the status bar meanwhile and holds the finished state briefly.
    /// </summary>
    internal sealed partial class Studio
    {
        private Border operationCard;
        private TextBlock operationHeading;
        private ProgressMeter operationMeter;
        private DispatcherTimer operationTimer;
        private bool operationActive;

        private void WireOperationCard()
        {
            operationCard = Find<Border>("OperationCard");
            operationHeading = Find<TextBlock>("OperationHeading");
            operationMeter = new ProgressMeter(Find<ProgressBar>("OperationProgress"), Find<TextBlock>("OperationPercent"),
                Find<TextBlock>("OperationStats"));
            Find<Button>("OperationCancel").Click += (sender, args) => engine.Cancel();
            operationTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(200) };
            operationTimer.Tick += (sender, args) => {
                operationTimer.Stop();
                if (operationActive)
                    ShowOperationCard();
            };
        }

        /// <summary>Starts following an extraction. Pass the result to the engine.</summary>
        private IProgress<EngineProgress> BeginProgress(string heading, bool archiveBytes)
        {
            operationActive = true;
            operationHeading.Text = heading;
            operationMeter.ArchiveBytes = archiveBytes;
            operationMeter.Reset(L.T("Preparando…"));
            operationTimer.Start();
            return operationMeter.Reporter;
        }

        /// <summary>Shows the full meter for a moment, if the card is on screen.</summary>
        private async Task FinishProgress()
        {
            operationTimer.Stop();
            if (operationActive && operationCard.Visibility == Visibility.Visible)
                await operationMeter.Complete();
        }

        private void EndProgress()
        {
            operationActive = false;
            operationTimer.Stop();
            if (operationCard.Visibility != Visibility.Visible)
                return;
            if (!SystemParameters.ClientAreaAnimation) {
                operationCard.Visibility = Visibility.Collapsed;
                return;
            }
            var fade = new DoubleAnimation(0, TimeSpan.FromMilliseconds(160));
            fade.Completed += (sender, args) => {
                if (!operationActive)
                    operationCard.Visibility = Visibility.Collapsed;
            };
            operationCard.BeginAnimation(UIElement.OpacityProperty, fade);
        }

        private void ShowOperationCard()
        {
            busyPanel.Visibility = Visibility.Collapsed;
            operationCard.Visibility = Visibility.Visible;
            var shift = (TranslateTransform)operationCard.RenderTransform;
            if (!SystemParameters.ClientAreaAnimation) {
                operationCard.BeginAnimation(UIElement.OpacityProperty, null);
                operationCard.Opacity = 1;
                return;
            }
            var ease = new CubicEase { EasingMode = EasingMode.EaseOut };
            operationCard.BeginAnimation(UIElement.OpacityProperty,
                new DoubleAnimation(0, 1, TimeSpan.FromMilliseconds(220)) { EasingFunction = ease });
            shift.BeginAnimation(TranslateTransform.YProperty,
                new DoubleAnimation(14, 0, TimeSpan.FromMilliseconds(260)) { EasingFunction = ease });
        }

        /// <summary>Documentation hook: shows the card with a fixed share of a sample extraction.</summary>
        internal async Task ShowProgressSample(double fraction)
        {
            IProgress<EngineProgress> progress = BeginProgress("Extraindo “Projeto Aurora.holo”", false);
            ShowOperationCard();
            const ulong total = 734003200;
            for (int step = 1; step <= 6; step++) {
                double share = fraction * step / 6;
                progress.Report(new EngineProgress {
                    DoneBytes = (ulong)(total * share), TotalBytes = total,
                    DoneFiles = (ulong)(1248 * share), TotalFiles = 1248
                });
                await Task.Delay(260);
            }
            await Task.Delay(500);
        }
    }
}
