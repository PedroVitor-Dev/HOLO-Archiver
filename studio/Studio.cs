using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Threading;
using Shapes = System.Windows.Shapes;

namespace HoloStudio
{
    internal enum Tone { Neutral, Busy, Success, Warning, Error }

    /// <summary>Main window: archive browser with toolbar, path bar, file list, folder tree and details.</summary>
    internal sealed partial class Studio
    {
        internal readonly Window Window;
        private readonly Engine engine;
        private readonly Settings settings;
        private readonly Grid root, facts;
        private readonly ListView rows;
        private readonly TreeView tree;
        private readonly TextBox query, preview;
        private readonly TextBlock status, totals, selectionText, resultsText, emptyText, previewTitle, detailsName, detailsKind,
            healthText, queryHint, dropText;
        private readonly StackPanel crumbs, busyPanel, recentList, recentPanel;
        private readonly Border welcome, resultsBar, detailsPane, treePane, healthBadge;
        private readonly Grid dropOverlay;
        private readonly Image detailsIcon;
        private readonly ToggleButton semantic;
        private readonly Button goUp, cancel, loadPreview, themeToggle;
        private readonly ColumnDefinition treeColumn, treeGap, detailsGap, detailsColumn;
        private readonly GridSplitter treeSplitter, detailsSplitter;
        private readonly Shapes.Path healthShape, healthMark;
        private readonly Shapes.Ellipse statusDot;
        private readonly GridView browseView, resultsView;
        private readonly DispatcherTimer previewTimer, busyTimer, dropTimer;
        private readonly Dictionary<string, Button> tools = new Dictionary<string, Button>();
        private readonly Dictionary<string, MenuItem> menu = new Dictionary<string, MenuItem>();

        internal ArchiveIndex Archive;
        internal bool Unattended;
        private string folder = "";
        private bool showingResults;
        private List<Item> hits;
        private string hitsQuery;
        private string sortKey = "Name";
        private bool sortAscending = true;
        private MountSession mounted;
        private bool busy, writes, closeRequested, protocolChecked, syncingTree, pendingPreview;
        private Health health;
        private string report, reportTitle;
        private Item previewed;

        internal Studio(Engine engine, Settings settings)
        {
            this.engine = engine;
            this.settings = settings;
            Window = Theme.LoadWindow("MainWindow.xaml");
            root = Find<Grid>("Root");
            facts = Find<Grid>("Facts");
            rows = Find<ListView>("Rows");
            tree = Find<TreeView>("Tree");
            query = Find<TextBox>("Query");
            preview = Find<TextBox>("Preview");
            status = Find<TextBlock>("Status");
            totals = Find<TextBlock>("Totals");
            selectionText = Find<TextBlock>("Selection");
            resultsText = Find<TextBlock>("ResultsText");
            emptyText = Find<TextBlock>("EmptyText");
            previewTitle = Find<TextBlock>("PreviewTitle");
            detailsName = Find<TextBlock>("DetailsName");
            detailsKind = Find<TextBlock>("DetailsKind");
            healthText = Find<TextBlock>("HealthText");
            queryHint = Find<TextBlock>("QueryHint");
            dropText = Find<TextBlock>("DropText");
            crumbs = Find<StackPanel>("Crumbs");
            busyPanel = Find<StackPanel>("BusyPanel");
            recentList = Find<StackPanel>("RecentList");
            recentPanel = Find<StackPanel>("RecentPanel");
            welcome = Find<Border>("Welcome");
            resultsBar = Find<Border>("ResultsBar");
            detailsPane = Find<Border>("DetailsPane");
            treePane = Find<Border>("TreePane");
            healthBadge = Find<Border>("HealthBadge");
            dropOverlay = Find<Grid>("DropOverlay");
            detailsIcon = Find<Image>("DetailsIcon");
            semantic = Find<ToggleButton>("Semantic");
            goUp = Find<Button>("GoUp");
            cancel = Find<Button>("Cancel");
            loadPreview = Find<Button>("LoadPreview");
            themeToggle = Find<Button>("ThemeToggle");
            treeColumn = Find<ColumnDefinition>("TreeColumn");
            treeGap = Find<ColumnDefinition>("TreeGap");
            detailsGap = Find<ColumnDefinition>("DetailsGap");
            detailsColumn = Find<ColumnDefinition>("DetailsColumn");
            treeSplitter = Find<GridSplitter>("TreeSplitter");
            detailsSplitter = Find<GridSplitter>("DetailsSplitter");
            healthShape = Find<Shapes.Path>("HealthShape");
            healthMark = Find<Shapes.Path>("HealthMark");
            statusDot = Find<Shapes.Ellipse>("StatusDot");
            browseView = (GridView)Window.Resources["BrowseView"];
            resultsView = (GridView)Window.Resources["ResultsView"];
            rows.View = browseView;

            previewTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(200) };
            previewTimer.Tick += async (sender, args) => {
                previewTimer.Stop();
                await AutoPreview();
            };
            busyTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(250) };
            busyTimer.Tick += (sender, args) => {
                busyTimer.Stop();
                if (busy && !operationActive)
                    busyPanel.Visibility = Visibility.Visible;
            };
            dropTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(80) };
            dropTimer.Tick += (sender, args) => {
                dropTimer.Stop();
                dropOverlay.Visibility = Visibility.Collapsed;
            };

            WireTools();
            WireMenu();
            WireUpdates();
            WireList();
            WireInput();
            WireMedia();
            WireOperationCard();
            ApplySettings();
            Theme.Changed += (sender, args) => {
                UpdateThemeControls();
                if (Archive != null) {
                    Archive.Root.Icon = Theme.Logo;
                    UpdateDetails();
                }
            };
            Find<TextBlock>("WelcomeVersion").Text = L.F("Versão {0}", Program.Version);
            UpdateThemeControls();
            ShowWelcome();
        }

        private T Find<T>(string name) where T : class
        {
            var found = Window.FindName(name) as T;
            if (found == null)
                throw new InvalidOperationException("Elemento ausente na janela: " + name);
            return found;
        }

        // ---------------------------------------------------------------- wiring

        private void WireList()
        {
            foreach (GridView view in new[] { browseView, resultsView })
                foreach (GridViewColumn column in view.Columns) {
                    var header = (GridViewColumnHeader)column.Header;
                    header.Click += (sender, args) => SortBy((string)((GridViewColumnHeader)sender).Tag);
                }
            rows.SelectionChanged += (sender, args) => {
                UpdateSelectionStatus();
                UpdateDetails();
                SetActionState();
                SchedulePreview();
            };
            rows.MouseDoubleClick += async (sender, args) => {
                var container = ItemsControl.ContainerFromElement(rows, (DependencyObject)args.OriginalSource) as ListViewItem;
                if (container != null)
                    await Activate(container.Content as Item);
            };
            rows.KeyDown += async (sender, args) => {
                if (args.Key == Key.Enter) {
                    args.Handled = true;
                    await Activate(rows.SelectedItem as Item);
                }
            };
            rows.ContextMenu = new ContextMenu();
            rows.ContextMenuOpening += (sender, args) => {
                rows.ContextMenu.Items.Clear();
                if (Archive == null || busy || Selected().Count == 0) {
                    args.Handled = true;
                    return;
                }
                foreach (Control entry in ContextItems())
                    rows.ContextMenu.Items.Add(entry);
            };
            tree.SelectedItemChanged += (sender, args) => {
                var node = args.NewValue as FolderNode;
                if (!syncingTree && node != null && Archive != null && (node.Path != folder || showingResults))
                    Navigate(node.Path, null);
            };
            Find<Button>("ClearResults").Click += (sender, args) => Navigate(folder, null);
            goUp.Click += (sender, args) => GoUp();
            loadPreview.Click += async (sender, args) => {
                var item = SingleSelection();
                if (item != null && !item.IsDirectory) {
                    previewed = null;
                    await LoadPreview(item);
                }
            };
        }

        private void WireInput()
        {
            query.TextChanged += (sender, args) => {
                queryHint.Visibility = query.Text.Length == 0 ? Visibility.Visible : Visibility.Collapsed;
            };
            query.KeyDown += async (sender, args) => {
                if (args.Key == Key.Enter) {
                    args.Handled = true;
                    await Search();
                } else if (args.Key == Key.Escape) {
                    args.Handled = true;
                    query.Clear();
                    if (showingResults)
                        Navigate(folder, null);
                    rows.Focus();
                }
            };
            semantic.Click += async (sender, args) => {
                if (showingResults && query.Text.Trim().Length > 0)
                    await Search();
            };
            cancel.Click += (sender, args) => {
                engine.Cancel();
                CancelDownload();
            };
            Window.PreviewKeyDown += async (sender, args) => await OnKey(args);
            Window.DragEnter += (sender, args) => OnDrag(args);
            Window.DragOver += (sender, args) => OnDrag(args);
            Window.DragLeave += (sender, args) => {
                dropTimer.Stop();
                dropTimer.Start();
            };
            Window.Drop += (sender, args) => {
                dropTimer.Stop();
                dropOverlay.Visibility = Visibility.Collapsed;
                string path = Dropped(args);
                if (path == null || busy)
                    return;
                // Leave the drop handler first: a dialog shown inside it would freeze the Explorer window.
                Window.Dispatcher.BeginInvoke(new Action(async () => {
                    Window.Activate();
                    if (IsArchive(path))
                        await OpenArchive(path);
                    else if (CanAddSnapshot && Directory.Exists(path))
                        await OfferSnapshot(path, true);
                    else
                        await Compress(path);
                }));
            };
            Window.Closing += (sender, args) => {
                if (busy) {
                    args.Cancel = true;
                    closeRequested = true;
                    if (!writes) {
                        engine.Cancel();
                        CancelDownload();
                    }
                    SetStatus(L.T("Aguardando a operação terminar para fechar a janela."), Tone.Busy);
                    return;
                }
                Unmount(false);
                SaveWindowState();
            };
        }

        private async Task OnKey(KeyEventArgs args)
        {
            ModifierKeys modifiers = Keyboard.Modifiers;
            Key key = args.Key == Key.System ? args.SystemKey : args.Key;
            bool control = modifiers == ModifierKeys.Control;
            bool typing = Keyboard.FocusedElement is TextBox;
            if (key == Key.Escape && busy && !writes) {
                args.Handled = true;
                engine.Cancel();
                CancelDownload();
            } else if (key == Key.Escape && showingResults && !typing) {
                args.Handled = true;
                Navigate(folder, null);
            } else if (control && key == Key.O) {
                args.Handled = true;
                await PickArchive();
            } else if (control && key == Key.N) {
                args.Handled = true;
                await Compress(null);
            } else if (control && key == Key.E) {
                args.Handled = true;
                await Extract();
            } else if (control && key == Key.T) {
                args.Handled = true;
                await Verify();
            } else if (control && key == Key.R) {
                args.Handled = true;
                await Heal();
            } else if (control && key == Key.M) {
                args.Handled = true;
                await ToggleMount();
            } else if (control && key == Key.W) {
                args.Handled = true;
                CloseArchive();
            } else if (control && key == Key.F && Archive != null) {
                args.Handled = true;
                query.Focus();
                query.SelectAll();
            } else if (key == Key.F5 && modifiers == ModifierKeys.None && Archive != null) {
                args.Handled = true;
                await Reload();
            } else if ((key == Key.Back && modifiers == ModifierKeys.None && !typing)
                       || (key == Key.Up && modifiers == ModifierKeys.Alt)) {
                args.Handled = true;
                GoUp();
            }
        }

        // ---------------------------------------------------------------- archive

        private static bool IsArchive(string path)
        {
            return File.Exists(path) && (string.Equals(Path.GetExtension(path), ".holo", StringComparison.OrdinalIgnoreCase) || ExternalArchive.Is(path));
        }

        internal async Task<bool> OpenArchive(string path)
        {
            string full = Path.GetFullPath(path);
            // A .holo cut by an extraction that frees space no longer opens; it can only be finished.
            if (Consume.Pending(full)) {
                if (Unattended || Prompt.Show(Window, PromptKind.Info, L.T("Extração em andamento"),
                    L.F("A extração de “{0}” liberando espaço foi interrompida. Parte do .holo já foi apagada, e os arquivos extraídos até agora estão guardados. Continue para terminar.", Path.GetFileName(full)),
                    null, L.T("Continuar a extração"), L.T("Agora não")) == 0)
                    await RunFreeingSpace(full, null);
                return false;
            }
            bool opened = await Operate(L.F("Abrindo {0}…", Path.GetFileName(full)), async () => {
                await CheckProtocol();
                bool external = !string.Equals(Path.GetExtension(full), ".holo", StringComparison.OrdinalIgnoreCase);
                string output = await engine.Read(external ? new[] { "compat", "list", full } : Paths.Reader("list", full, "--long"));
                ArchiveIndex index = ArchiveIndex.Parse(full, output, external);
                index.Root.Icon = Theme.Logo;
                if (mounted != null && !string.Equals(mounted.Archive, index.File, StringComparison.OrdinalIgnoreCase))
                    Unmount(false);
                Archive = index;
                health = null;
                report = null;
                hits = null;
                folder = "";
                query.Clear();
                tree.ItemsSource = new[] { index.Root };
                welcome.Visibility = Visibility.Collapsed;
                Window.Title = index.Name + " — HOLO Studio";
                settings.Remember(full);
                RefreshRecent();
                Navigate("", null);
                string summary = L.F("{0} e {1}.", Format.Count(index.FolderCount, "pasta", "pastas"),
                    Format.Count(index.FileCount, "arquivo", "arquivos"));
                if (index.DictionaryStatus != null && index.DictionaryStatus != "available")
                    SetStatus(L.F("Dicionário externo indisponível: algumas entradas podem exigir o .hdict. {0}", summary), Tone.Warning);
                else
                    SetStatus(index.Name + " aberto. " + summary, Tone.Success);
            });
            if (opened)
                rows.Focus();
            return opened;
        }

        private async Task Reload()
        {
            if (Archive == null)
                return;
            string current = folder;
            if (await OpenArchive(Archive.File) && Archive.Children.ContainsKey(current))
                Navigate(current, null);
        }

        internal void CloseArchive()
        {
            if (busy || Archive == null)
                return;
            Unmount(false);
            Archive = null;
            hits = null;
            health = null;
            report = null;
            tree.ItemsSource = null;
            rows.ItemsSource = null;
            Window.Title = "HOLO Studio";
            ShowWelcome();
        }

        private void ShowWelcome()
        {
            welcome.Visibility = Visibility.Visible;
            crumbs.Children.Clear();
            var placeholder = new TextBlock {
                Text = L.T("Nenhum arquivo aberto"), VerticalAlignment = VerticalAlignment.Center, Margin = new Thickness(4, 0, 0, 0)
            };
            placeholder.SetResourceReference(TextBlock.ForegroundProperty, "B.TextFaint");
            crumbs.Children.Add(placeholder);
            totals.Text = "";
            selectionText.Text = "";
            RefreshRecent();
            SetStatus(L.T("Abra um arquivo .holo ou arraste arquivos e pastas para esta janela."), Tone.Neutral);
            SetActionState();
        }

        private void RefreshRecent()
        {
            recentList.Children.Clear();
            var recentMenu = menu["Recent"];
            recentMenu.Items.Clear();
            foreach (string path in settings.Recent.Take(6)) {
                string target = path;
                var row = new DockPanel();
                row.Children.Add(new Image {
                    Source = Shell.Icon(target, false, false), Width = 16, Height = 16, Margin = new Thickness(0, 0, 10, 0)
                });
                var folderText = new TextBlock {
                    Text = Path.GetDirectoryName(target), FontSize = 12,
                    TextTrimming = TextTrimming.CharacterEllipsis, Margin = new Thickness(12, 0, 0, 0),
                    VerticalAlignment = VerticalAlignment.Center
                };
                folderText.SetResourceReference(TextBlock.ForegroundProperty, "B.TextMuted");
                DockPanel.SetDock(folderText, Dock.Right);
                row.Children.Add(folderText);
                row.Children.Add(new TextBlock {
                    Text = Path.GetFileName(target), FontWeight = FontWeights.SemiBold,
                    TextTrimming = TextTrimming.CharacterEllipsis, VerticalAlignment = VerticalAlignment.Center
                });
                var button = new Button {
                    Style = (Style)Theme.Resource("Link"), Content = row, ToolTip = target,
                    HorizontalContentAlignment = HorizontalAlignment.Stretch, Padding = new Thickness(8, 6, 8, 6)
                };
                button.SetResourceReference(Control.ForegroundProperty, "B.Text");
                button.Click += async (sender, args) => await OpenRecent(target);
                recentList.Children.Add(button);
                var item = new MenuItem { Header = Path.GetFileName(target), ToolTip = target };
                item.Click += async (sender, args) => await OpenRecent(target);
                recentMenu.Items.Add(item);
            }
            recentPanel.Visibility = recentList.Children.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
            recentMenu.IsEnabled = recentMenu.Items.Count > 0;
        }

        private async Task OpenRecent(string path)
        {
            if (busy)
                return;
            if (!File.Exists(path)) {
                settings.Recent.Remove(path);
                settings.Save();
                RefreshRecent();
                ShowError(L.T("Arquivo não encontrado"), L.F("O arquivo foi movido ou apagado:\n{0}", path));
                return;
            }
            await OpenArchive(path);
        }

        // ---------------------------------------------------------------- navigation

        internal void Navigate(string target, string select)
        {
            if (Archive == null)
                return;
            if (!Archive.Children.ContainsKey(target))
                target = "";
            folder = target;
            showingResults = false;
            resultsBar.Visibility = Visibility.Collapsed;
            if (rows.View != browseView)
                rows.View = browseView;
            if (sortKey == "Folder" || sortKey == "Offset" || sortKey == "Score") {
                sortKey = "Name";
                sortAscending = true;
            }
            var items = new List<Item>(Archive.Children[folder]);
            items.Sort(ArchiveIndex.Compare(sortKey, sortAscending));
            if (folder.Length > 0)
                items.Insert(0, new Item {
                    Name = "..", Path = Parent(folder), IsParent = true, IsDirectory = true,
                    Icon = Shell.Icon("", true, false), TypeName = ""
                });
            rows.ItemsSource = items;
            UpdateSortMarks();
            emptyText.Text = L.T("Esta pasta está vazia.");
            emptyText.Visibility = Archive.Children[folder].Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            if (select != null) {
                Item chosen = items.FirstOrDefault(item => item.Path == select);
                if (chosen != null) {
                    rows.SelectedItem = chosen;
                    rows.ScrollIntoView(chosen);
                }
            }
            UpdateCrumbs();
            SyncTree();
            UpdateTotals();
            UpdateSelectionStatus();
            UpdateDetails();
            SetActionState();
        }

        private static string Parent(string path)
        {
            int slash = path.LastIndexOf('/');
            return slash < 0 ? "" : path.Substring(0, slash);
        }

        internal void GoUp()
        {
            if (Archive == null)
                return;
            if (showingResults) {
                Navigate(folder, null);
                return;
            }
            if (folder.Length > 0)
                Navigate(Parent(folder), folder);
        }

        private async Task Activate(Item item)
        {
            if (item == null || Archive == null)
                return;
            if (item.IsParent) {
                GoUp();
            } else if (item.IsHit) {
                Navigate(Parent(item.Path), item.Path);
            } else if (item.IsDirectory) {
                Navigate(item.Path, null);
                if (rows.Items.Count > 0) {
                    rows.SelectedIndex = folder.Length > 0 && rows.Items.Count > 1 ? 1 : 0;
                    var container = rows.ItemContainerGenerator.ContainerFromIndex(rows.SelectedIndex) as ListViewItem;
                    if (container != null)
                        container.Focus();
                }
            } else {
                await View();
            }
        }

        private void SortBy(string key)
        {
            if (key == null || Archive == null)
                return;
            if (key == "Modified")
                key = "Name";
            if (sortKey == key)
                sortAscending = !sortAscending;
            else {
                sortKey = key;
                sortAscending = key != "Score" && key != "Size" && key != "Stored";
            }
            if (showingResults) {
                var sorted = new List<Item>(hits);
                sorted.Sort(ArchiveIndex.Compare(sortKey, sortAscending));
                rows.ItemsSource = sorted;
            } else {
                var selected = rows.SelectedItem as Item;
                Navigate(folder, selected == null ? null : selected.Path);
            }
            UpdateSortMarks();
        }

        private void UpdateSortMarks()
        {
            GridView view = showingResults ? resultsView : browseView;
            foreach (GridViewColumn column in view.Columns) {
                var header = (GridViewColumnHeader)column.Header;
                string key = (string)header.Tag;
                Glyph.SetSort(header, key == sortKey ? (sortAscending ? "Ascending" : "Descending") : null);
            }
        }

        private void UpdateCrumbs()
        {
            crumbs.Children.Clear();
            AddCrumb(Archive.Name, "", folder.Length == 0 && !showingResults);
            string path = "";
            foreach (string part in folder.Split(new[] { '/' }, StringSplitOptions.RemoveEmptyEntries)) {
                path = path.Length == 0 ? part : path + "/" + part;
                crumbs.Children.Add(CrumbSeparator());
                AddCrumb(part, path, path == folder && !showingResults);
            }
            if (showingResults) {
                crumbs.Children.Add(CrumbSeparator());
                var label = new TextBlock {
                    Text = L.T("Resultados da busca"), FontWeight = FontWeights.SemiBold, VerticalAlignment = VerticalAlignment.Center,
                    Margin = new Thickness(6, 0, 0, 0)
                };
                crumbs.Children.Add(label);
            }
        }

        private void AddCrumb(string text, string target, bool current)
        {
            var button = new Button {
                Style = (Style)Theme.Resource("Crumb"), Content = text,
                FontWeight = current ? FontWeights.SemiBold : FontWeights.Normal,
                ToolTip = target.Length == 0 ? Archive.File : target
            };
            button.Click += (sender, args) => Navigate(target, null);
            crumbs.Children.Add(button);
        }

        private static UIElement CrumbSeparator()
        {
            var chevron = new Shapes.Path {
                Data = (Geometry)Theme.Resource("G.Chevron"), StrokeThickness = 2.4,
                StrokeStartLineCap = PenLineCap.Round, StrokeEndLineCap = PenLineCap.Round, StrokeLineJoin = PenLineJoin.Round
            };
            chevron.SetResourceReference(Shapes.Shape.StrokeProperty, "B.TextFaint");
            var canvas = new Canvas { Width = 24, Height = 24 };
            canvas.Children.Add(chevron);
            return new Viewbox { Width = 10, Height = 10, Margin = new Thickness(2, 0, 2, 0), Child = canvas };
        }

        private void SyncTree()
        {
            FolderNode node;
            if (Archive == null || !Archive.Nodes.TryGetValue(folder, out node))
                return;
            syncingTree = true;
            try {
                for (FolderNode parent = node.Parent; parent != null; parent = parent.Parent)
                    parent.IsExpanded = true;
                node.IsSelected = true;
            } finally {
                Window.Dispatcher.BeginInvoke(new Action(() => syncingTree = false), DispatcherPriority.Background);
            }
        }

        // ---------------------------------------------------------------- search

        internal async Task<bool> Search()
        {
            string phrase = query.Text.Trim();
            if (busy || Archive == null || Archive.External || phrase.Length == 0)
                return false;
            bool concepts = semantic.IsChecked == true;
            string note = null;
            bool done = await Operate(concepts ? L.T("Buscando por conceitos…") : L.T("Buscando no conteúdo…"), async () => {
                EngineReply reply = await engine.Run(concepts
                    ? Paths.Reader("search", Archive.File, phrase, "--semantic")
                    : Paths.Reader("search", Archive.File, phrase));
                if (reply.ExitCode != 0)
                    throw new IOException(Clean(reply.Error));
                var found = new List<Item>();
                foreach (string line in ArchiveIndex.Lines(reply.Output)) {
                    string[] fields = line.Split('\t');
                    ulong offset;
                    double score = 0;
                    if ((fields.Length != 2 && fields.Length != 4)
                        || !ulong.TryParse(fields[0], NumberStyles.None, CultureInfo.InvariantCulture, out offset)
                        || (fields.Length == 4 && !double.TryParse(fields[2], NumberStyles.Float, CultureInfo.InvariantCulture, out score)))
                        throw new IOException(L.T("Resposta de busca inválida."));
                    string path = fields[fields.Length - 1];
                    Item entry;
                    Archive.Entries.TryGetValue(path, out entry);
                    string name = path.Substring(path.LastIndexOf('/') + 1);
                    found.Add(new Item {
                        Name = name, Path = path, IsHit = true, Offset = offset, Score = score, Semantic = fields.Length == 4,
                        Icon = Shell.Icon(name, false, false), TypeName = Shell.TypeName(name, false),
                        Size = entry == null ? 0 : entry.Size, Stored = entry == null ? 0 : entry.Stored,
                        Hash = entry == null ? null : entry.Hash
                    });
                }
                if (reply.Error.Contains("no semantic results"))
                    note = Archive.SemanticIndex ? L.T("Sem resultados por conceito; mostrando a busca exata.")
                        : L.T("Este arquivo não tem índice semântico; mostrando a busca exata. Use Indexar para criar uma cópia indexada.");
                else if (reply.Error.Contains("partial search"))
                    note = L.T("Busca parcial: o limite de leitura foi atingido.");
                ShowResults(found, phrase, concepts && found.Count > 0 && found[0].Semantic);
            });
            if (done && note != null)
                SetStatus(hits.Count + " resultado(s). " + note, Tone.Warning);
            return done;
        }

        private void ShowResults(List<Item> found, string phrase, bool concepts)
        {
            hits = found;
            hitsQuery = phrase;
            showingResults = true;
            rows.View = resultsView;
            sortKey = concepts ? "Score" : "Offset";
            sortAscending = !concepts;
            rows.ItemsSource = new List<Item>(found);
            UpdateSortMarks();
            resultsBar.Visibility = Visibility.Visible;
            resultsText.Text = L.F("{0} para “{1}”", found.Count == 0 ? L.T("Nenhum resultado") : Format.Count(found.Count, "resultado", "resultados"), phrase)
                + " · " + (concepts ? L.T("busca por conceitos") : L.T("busca exata"));
            emptyText.Text = L.T("Nenhuma entrada contém esse texto.");
            emptyText.Visibility = found.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
            UpdateCrumbs();
            UpdateSelectionStatus();
            UpdateDetails();
            SetActionState();
            SetStatus(Format.Count(found.Count, "resultado", "resultados") + ".", found.Count > 0 ? Tone.Success : Tone.Neutral);
            if (found.Count > 0)
                rows.SelectedIndex = 0;
        }

        // ---------------------------------------------------------------- details and preview

        private List<Item> Selected()
        {
            return rows.SelectedItems.Cast<Item>().Where(item => !item.IsParent).ToList();
        }

        private Item SingleSelection()
        {
            List<Item> selected = Selected();
            return selected.Count == 1 ? selected[0] : null;
        }

        private void SchedulePreview()
        {
            previewTimer.Stop();
            Item item = SingleSelection();
            if (PreviewsItself && item != null && !item.IsDirectory && item != previewed && detailsPane.Visibility == Visibility.Visible)
                previewTimer.Start();
        }

        private async Task AutoPreview()
        {
            Item item = SingleSelection();
            if (!PreviewsItself || item == null || item.IsDirectory || item == previewed || detailsPane.Visibility != Visibility.Visible)
                return;
            if (busy) {
                pendingPreview = true;
                return;
            }
            await LoadPreview(item);
        }

        internal async Task<bool> LoadPreview(Item item)
        {
            if (Archive == null)
                return false;
            string kind = MediaKind(item.Name);
            if (kind != null && !item.IsHit)
                return await LoadMedia(item, kind);
            if (Archive.External)
                return await LoadExternalText(item);
            pendingPreview = false;
            string text = null;
            bool done = await Operate(L.T("Carregando a prévia…"), async () => {
                text = await engine.Read(Paths.Reader("preview", Archive.File, item.Path,
                    item.Offset.ToString(CultureInfo.InvariantCulture), "16384"));
            }, true);
            if (!done || SingleSelection() != item)
                return done;
            ShowTextPreview(item, text);
            return true;
        }

        private void ShowTextPreview(Item item, string text)
        {
            previewed = item;
            previewTitle.Text = item.IsHit ? L.F("PRÉVIA A PARTIR DO BYTE {0}", item.Offset.ToString("N0", Format.Culture)) : L.T("PRÉVIA · ATÉ 16 KB");
            if (LooksBinary(text)) {
                previewTitle.Text = L.T("PRÉVIA");
                ShowNote(L.F("Sem prévia de texto: o conteúdo é binário ({0}). Use Extrair para abri-lo no programa adequado.", item.TypeName));
                loadPreview.Visibility = Visibility.Collapsed;
                return;
            }
            ShowText();
            preview.Text = text.Length == 0 ? (item.Size == 0 ? "(arquivo vazio)" : "") : text;
            preview.ScrollToHome();
            loadPreview.Visibility = Visibility.Collapsed;
            if (item.IsHit && !item.Semantic && hitsQuery != null && text.StartsWith(hitsQuery, StringComparison.Ordinal))
                preview.Select(0, hitsQuery.Length);
            if (item.Size > 16384 && !item.IsHit)
                SetStatus(L.F("Prévia dos primeiros 16 KB de {0}.", Format.Bytes(item.Size)), Tone.Neutral);
        }

        internal string PreviewText { get { return preview.Text; } }

        private void UpdateDetails()
        {
            if (Archive == null)
                return;
            facts.Children.Clear();
            facts.RowDefinitions.Clear();
            healthBadge.Visibility = Visibility.Collapsed;
            loadPreview.Visibility = Visibility.Collapsed;
            List<Item> selected = Selected();
            if (selected.Count == 1 && !selected[0].IsDirectory) {
                ShowFileDetails(selected[0]);
                return;
            }
            previewed = null;
            if (selected.Count == 1) {
                ShowFolderDetails(selected[0]);
            } else if (selected.Count > 1) {
                detailsIcon.Source = Shell.Icon("", true, true);
                detailsName.Text = Format.Count(selected.Count, "item selecionado", "itens selecionados");
                detailsKind.Text = L.T("Seleção");
                ulong size = 0, stored = 0;
                int files = 0, folders = 0;
                foreach (Item item in selected) {
                    size += item.Size;
                    stored += item.Stored;
                    if (item.IsDirectory) { folders++; files += item.Files; folders += item.Folders; }
                    else files++;
                }
                AddFact("Conteúdo", L.F("{0}, {1}", Format.Count(folders, "pasta", "pastas"), Format.Count(files, "arquivo", "arquivos")));
                AddFact("Tamanho", SizeFact(size));
                AddFact("Comprimido", StoredFact(stored, size));
                ShowReport(null, null);
            } else if (folder.Length > 0 && !showingResults) {
                ShowFolderDetails(Archive.Entries[folder]);
            } else {
                ShowArchiveDetails();
            }
        }

        private void ShowArchiveDetails()
        {
            detailsIcon.Source = Theme.Logo;
            detailsName.Text = Archive.Name;
            if (Archive.External) {
                detailsKind.Text = Archive.Format;
                AddFact("Contêiner", Format.Bytes(Archive.Bytes));
                AddFact("Conteúdo", L.F("{0}, {1}", Format.Count(Archive.FolderCount, "pasta", "pastas"),
                    Format.Count(Archive.FileCount, "arquivo", "arquivos")));
                AddFact("Local", Path.GetDirectoryName(Archive.File));
                ShowReport(reportTitle, report);
                return;
            }
            detailsKind.Text = L.F(Archive.FolderSource ? "Arquivo HOLO · formato {0} · pasta" : "Arquivo HOLO · formato {0} · arquivo único", Archive.Format);
            AddFact("Contêiner", Format.Bytes(Archive.Bytes), false, Format.Exact(Archive.Bytes));
            AddFact("Original", Format.Bytes(Archive.Original));
            AddFact("Comprimido", StoredFact(Archive.Stored, Archive.Original));
            ulong overhead = Archive.Bytes > Archive.Stored ? Archive.Bytes - Archive.Stored : 0;
            string level = L.T(Archive.Protection == "none" ? "Nenhuma" : Archive.Protection == "high" ? "Alta"
                : Archive.Protection == "normal" ? "Normal" : Archive.Protection == "chameleon" ? "Camaleão" : "Personalizada");
            AddFact("Proteção", level + " · " + Format.Bytes(overhead) + " (" + Format.Percent(overhead, Archive.Stored) + ")", false,
                L.T("Símbolos de reparo RaptorQ e metadados: tudo o que o contêiner guarda além dos dados comprimidos."));
            AddFact("Conteúdo", L.F("{0}, {1}", Format.Count(Archive.FolderCount, "pasta", "pastas"),
                Format.Count(Archive.FileCount, "arquivo", "arquivos")));
            AddFact("Busca semântica", Archive.SemanticIndex ? L.T("Índice incluído") : L.T("Sem índice. Use Indexar para criar uma cópia."));
            if (Archive.DictionaryStatus != null)
                AddFact("Dicionário", Archive.DictionaryStatus == "available" ? L.T("Disponível no cache") : L.Engine(Archive.DictionaryStatus));
            AddFact("Local", Path.GetDirectoryName(Archive.File));
            if (health != null)
                ShowHealth();
            ShowReport(reportTitle, report);
        }

        private void ShowFolderDetails(Item item)
        {
            detailsIcon.Source = Shell.Icon("", true, true);
            detailsName.Text = item.Name;
            detailsKind.Text = item.IsHit ? L.T("Resultado") : Shell.TypeName("", true);
            AddFact("Conteúdo", L.F("{0}, {1}", Format.Count(item.Folders, "pasta", "pastas"), Format.Count(item.Files, "arquivo", "arquivos")));
            AddFact("Tamanho", SizeFact(item.Size));
            if (!Archive.External)
                AddFact("Comprimido", StoredFact(item.Stored, item.Size));
            AddFact("Caminho", item.Path);
            ShowReport(null, null);
        }

        private void ShowFileDetails(Item item)
        {
            detailsIcon.Source = Shell.Icon(item.Name, false, true);
            detailsName.Text = item.Name;
            detailsKind.Text = item.TypeName;
            AddFact("Tamanho", SizeFact(item.Size));
            // The compatibility engine does not report what each entry of a ZIP, 7z or RAR takes in the container.
            if (!Archive.External)
                AddFact("Comprimido", item.Stored == 0 && item.Size > 0 ? L.T("0 bytes · conteúdo repetido") : StoredFact(item.Stored, item.Size));
            if (item.IsHit) {
                AddFact("Posição", L.F("byte {0}", item.Offset.ToString("N0", Format.Culture)));
                if (item.Semantic)
                    AddFact("Relevância", item.Score.ToString("0.000", Format.Culture));
            }
            AddFact("Pasta", item.Folder);
            if (item.Hash != null)
                AddFact("BLAKE3", item.Hash, true);
            previewTitle.Visibility = Visibility.Visible;
            previewArea.Visibility = Visibility.Visible;
            if (item != previewed) {
                ShowText();
                previewTitle.Text = L.T("PRÉVIA");
                preview.Text = "";
                if (busy || !PreviewsItself || detailsPane.Visibility != Visibility.Visible)
                    loadPreview.Visibility = Visibility.Visible;
            }
        }

        private static string SizeFact(ulong bytes)
        {
            return bytes < 1024 ? Format.Exact(bytes) : Format.Bytes(bytes) + "  (" + Format.Exact(bytes) + ")";
        }

        private static string StoredFact(ulong stored, ulong original)
        {
            return Format.Bytes(stored) + "  (" + Format.Percent(stored, original) + ")";
        }

        private void ShowReport(string title, string text)
        {
            bool visible = text != null;
            ShowText();
            previewTitle.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
            previewArea.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
            if (visible) {
                previewTitle.Text = title;
                preview.Text = text;
            }
        }

        private void AddFact(string label, string value, bool mono = false, string tip = null)
        {
            int row = facts.RowDefinitions.Count;
            facts.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            // Labels are catalog keys: AddFact("Tamanho", ...) shows the label in the chosen language.
            var name = new TextBlock { Text = L.T(label), Style = (Style)Theme.Resource("FactLabel") };
            Grid.SetRow(name, row);
            var text = new TextBox { Text = value, Style = (Style)Theme.Resource("FactValue"), ToolTip = tip };
            AutomationPropertiesName(text, label);
            if (mono) {
                text.FontFamily = (FontFamily)Theme.Resource("F.Mono");
                text.FontSize = 11.5;
            }
            Grid.SetRow(text, row);
            Grid.SetColumn(text, 1);
            facts.Children.Add(name);
            facts.Children.Add(text);
        }

        private static void AutomationPropertiesName(DependencyObject target, string name)
        {
            System.Windows.Automation.AutomationProperties.SetName(target, name);
        }

        private void ShowHealth()
        {
            string line = "G.Circle", mark = "G.Check", tone = "B.Success", soft = "B.SuccessSoft", text;
            if (health.State == "Intact") {
                text = L.T("Íntegro. Cabeçalho, grupos de proteção e arquivos conferem.");
            } else if (health.State == "Recovered") {
                line = "G.Triangle"; mark = "G.Exclaim"; tone = "B.Warning"; soft = "B.WarningSoft";
                text = L.T("A proteção corrigiu danos neste arquivo. Use Reparar para gravar uma cópia íntegra.");
            } else {
                line = "G.Circle"; mark = "G.Cross"; tone = "B.Danger"; soft = "B.DangerSoft";
                text = L.F("Faltam dados em {0}. Use Resgatar para exportar os arquivos completos.", Format.Count(health.MissingFiles, "arquivo", "arquivos"));
            }
            healthShape.Data = (Geometry)Theme.Resource(line);
            healthMark.Data = (Geometry)Theme.Resource(mark);
            healthShape.SetResourceReference(Shapes.Shape.StrokeProperty, tone);
            healthMark.SetResourceReference(Shapes.Shape.StrokeProperty, tone);
            healthBadge.SetResourceReference(Border.BackgroundProperty, soft);
            healthBadge.SetResourceReference(Border.BorderBrushProperty, tone);
            healthText.Text = text;
            healthBadge.Visibility = Visibility.Visible;
        }

        // ---------------------------------------------------------------- status

        private void UpdateTotals()
        {
            if (Archive == null) {
                totals.Text = "";
                return;
            }
            List<Item> items = Archive.Children[folder];
            int files = items.Count(item => !item.IsDirectory), folders = items.Count - files;
            ulong size = 0;
            foreach (Item item in items)
                size += item.Size;
            totals.Text = L.F("Pasta: {0}, {1}", Format.Count(folders, "pasta", "pastas"), Format.Count(files, "arquivo", "arquivos"))
                + " · " + Format.Bytes(size);
        }

        private void UpdateSelectionStatus()
        {
            List<Item> selected = Selected();
            if (selected.Count == 0) {
                selectionText.Text = "";
                return;
            }
            ulong size = 0;
            foreach (Item item in selected)
                size += item.Size;
            selectionText.Text = L.F("Seleção: {0}", Format.Count(selected.Count, "item", "itens")) + " · " + Format.Bytes(size);
        }

        internal void SetStatus(string message, Tone tone)
        {
            status.Text = message;
            status.ToolTip = message;
            string brush = tone == Tone.Success ? "B.Success" : tone == Tone.Warning ? "B.Warning"
                : tone == Tone.Error ? "B.Danger" : tone == Tone.Busy ? "B.Accent" : "B.TextFaint";
            statusDot.SetResourceReference(Shapes.Shape.FillProperty, brush);
        }

        internal string StatusText { get { return status.Text; } }

        // ---------------------------------------------------------------- busy state

        internal async Task<bool> Operate(string message, Func<Task> action, bool quiet = false)
        {
            if (busy)
                return false;
            SetBusy(true);
            string before = status.Text;
            if (!quiet)
                SetStatus(message, Tone.Busy);
            try {
                await action();
                return true;
            } catch (OperationCanceledException) {
                SetStatus(L.T("Operação cancelada. Nenhum arquivo parcial foi mantido."), Tone.Warning);
            } catch (IOException error) {
                Fail(quiet ? L.T("Não foi possível carregar a prévia") : L.T("Não foi possível concluir"), Clean(error.Message), quiet);
            } catch (UnauthorizedAccessException error) {
                Fail(L.T("Acesso negado"), error.Message, quiet);
            } catch (ArgumentException error) {
                Fail(L.T("Caminho inválido"), error.Message, quiet);
            } catch (NotSupportedException error) {
                Fail(L.T("Caminho inválido"), error.Message, quiet);
            } catch (System.ComponentModel.Win32Exception error) {
                Fail(L.T("Motor HOLO indisponível"), L.F("Não foi possível iniciar o motor HOLO (holo.exe). {0}", error.Message), false);
            } finally {
                writes = false;
                SetBusy(false);
                if (closeRequested)
                    Window.Close();
                else if (pendingPreview)
                    SchedulePreview();
            }
            return false;
        }

        private void Fail(string heading, string message, bool quiet)
        {
            SetStatus(message, Tone.Error);
            if (!quiet && !Unattended && Window.IsVisible)
                ShowError(heading, message);
        }

        internal void ShowError(string heading, string message)
        {
            if (Unattended)
                SetStatus(message, Tone.Error);
            else
                Prompt.Error(Window, heading, message);
        }

        internal static string Clean(string message)
        {
            string text = (message ?? "").Trim();
            if (text.StartsWith("holo: ", StringComparison.Ordinal))
                text = text.Substring(6);
            // The engine writes English for the Studio; the Studio shows it in the chosen language.
            return text.Length == 0 ? L.T("O motor HOLO encerrou sem detalhes.") : L.Engine(text);
        }

        private void SetBusy(bool value)
        {
            busy = value;
            if (value)
                busyTimer.Start();
            else {
                busyTimer.Stop();
                busyPanel.Visibility = Visibility.Collapsed;
            }
            SetActionState();
        }

        internal bool Busy { get { return busy; } }

        private void SetActionState()
        {
            bool open = Archive != null, idle = !busy;
            bool native = open && !Archive.External;
            Item single = SingleSelection();
            Enable("Compress", idle);
            Enable("Extract", idle && open);
            Enable("ExtractFree", idle && open && !Archive.External);
            Enable("Verify", idle && open);
            Enable("Heal", idle && native && Archive.SnapshotCount == 0);
            Enable("SnapshotAdd", idle && CanAddSnapshot);
            Enable("Snapshots", idle && CanAddSnapshot);
            Enable("Salvage", idle && native);
            Enable("View", idle && native && single != null);
            Enable("Mount", idle && (native || mounted != null));
            Enable("Index", idle && native && Archive.SnapshotCount == 0 && Archive.Protection != "chameleon");
            Enable("Dictionaries", idle);
            Enable("Reverse", idle);
            Enable("ReverseFolder", idle);
            Enable("Recompile", idle);
            Enable("Open", idle);
            Enable("Recent", idle && settings.Recent.Count > 0);
            Enable("Close", idle && open);
            Enable("Reveal", open);
            Enable("Search", native);
            Enable("Refresh", idle && open);
            query.IsEnabled = semantic.IsEnabled = native;
            goUp.IsEnabled = open && (folder.Length > 0 || showingResults);
            cancel.IsEnabled = busy && !writes;
        }

        private void Enable(string name, bool enabled)
        {
            Button button;
            if (tools.TryGetValue(name, out button))
                button.IsEnabled = enabled;
            MenuItem item;
            if (menu.TryGetValue(name, out item))
                item.IsEnabled = enabled;
        }

        // ---------------------------------------------------------------- drag and drop

        private static string Dropped(DragEventArgs args)
        {
            var files = args.Data.GetData(DataFormats.FileDrop) as string[];
            return files != null && files.Length == 1 && Files.Exists(files[0]) ? files[0] : null;
        }

        private void OnDrag(DragEventArgs args)
        {
            dropTimer.Stop();
            var files = args.Data.GetData(DataFormats.FileDrop) as string[];
            string path = Dropped(args);
            args.Effects = path == null || busy ? DragDropEffects.None : DragDropEffects.Copy;
            args.Handled = true;
            if (files == null)
                return;
            dropText.Text = busy ? L.T("Aguarde a operação atual terminar")
                : path == null ? L.T("Arraste um item por vez")
                : IsArchive(path) ? L.F("Solte para abrir {0}", Path.GetFileName(path))
                : CanAddSnapshot && Directory.Exists(path) ? L.F("Solte para adicionar um snapshot a {0}", Archive.Name)
                : L.F("Solte para compactar {0}", Path.GetFileName(path.TrimEnd('\\')));
            dropOverlay.Visibility = Visibility.Visible;
        }

        // ---------------------------------------------------------------- appearance

        private void ApplySettings()
        {
            if (settings.Width >= 840 && settings.Height >= 540) {
                Window.Width = Math.Min(settings.Width, SystemParameters.WorkArea.Width);
                Window.Height = Math.Min(settings.Height, SystemParameters.WorkArea.Height);
            }
            if (settings.Maximized)
                Window.WindowState = WindowState.Maximized;
            ApplyScale(settings.Scale);
            ShowTree(settings.ShowTree);
            ShowDetails(settings.ShowDetails);
            UpdateThemeControls();
        }

        private void SaveWindowState()
        {
            settings.Maximized = Window.WindowState == WindowState.Maximized;
            Rect bounds = Window.RestoreBounds;
            if (!bounds.IsEmpty && bounds.Width > 0) {
                settings.Width = bounds.Width;
                settings.Height = bounds.Height;
            }
            settings.Save();
        }

        internal void ApplyScale(int percent)
        {
            settings.Scale = percent;
            double factor = percent / 100.0;
            root.LayoutTransform = percent == 100 ? Transform.Identity : new ScaleTransform(factor, factor);
            TextOptions.SetTextFormattingMode(root, percent == 100 ? TextFormattingMode.Display : TextFormattingMode.Ideal);
            Check("Scale100", percent == 100);
            Check("Scale125", percent == 125);
            Check("Scale150", percent == 150);
        }

        internal void ShowTree(bool visible)
        {
            settings.ShowTree = visible;
            treePane.Visibility = treeSplitter.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
            treeColumn.MinWidth = visible ? 150 : 0;
            treeColumn.Width = visible ? new GridLength(210) : new GridLength(0);
            treeGap.Width = new GridLength(visible ? 8 : 0);
            Check("ShowTree", visible);
        }

        internal void ShowDetails(bool visible)
        {
            settings.ShowDetails = visible;
            detailsPane.Visibility = detailsSplitter.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
            detailsColumn.MinWidth = visible ? 240 : 0;
            detailsColumn.Width = visible ? new GridLength(316) : new GridLength(0);
            detailsGap.Width = new GridLength(visible ? 8 : 0);
            Check("ShowDetails", visible);
            if (visible)
                SchedulePreview();
        }

        internal void SetTheme(ThemeMode mode)
        {
            settings.ThemeChoice = mode;
            Theme.Apply(mode);
            settings.Save();
        }

        private void UpdateThemeControls()
        {
            Check("ThemeSystem", settings.ThemeChoice == ThemeMode.System);
            Check("ThemeLight", settings.ThemeChoice == ThemeMode.Light);
            Check("ThemeDark", settings.ThemeChoice == ThemeMode.Dark);
            Glyph.SetLine(themeToggle, (Geometry)Theme.Resource(Theme.Dark ? "G.SunCore" : "G.Moon"));
            Glyph.SetAccent(themeToggle, Theme.Dark ? (Geometry)Theme.Resource("G.SunRays") : null);
            themeToggle.ToolTip = Theme.Dark ? L.T("Usar o tema claro") : L.T("Usar o tema escuro");
        }

        private void Check(string name, bool value)
        {
            MenuItem item;
            if (menu.TryGetValue(name, out item))
                item.IsChecked = value;
        }
    }
}
