using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.Serialization;
using System.Runtime.Serialization.Json;
using System.Security;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows;

namespace HoloStudio
{
    /// <summary>One of the eight HOLO languages.</summary>
    internal sealed class Language
    {
        internal string Tag;
        /// <summary>The language name written in itself.</summary>
        internal string Name;
        internal bool RightToLeft;
    }

    [DataContract]
    internal sealed class Catalog
    {
        [DataMember(Name = "_meta")] internal Dictionary<string, string> Meta { get; set; }
        [DataMember(Name = "messages")] internal Dictionary<string, string> Messages { get; set; }
    }

    /// <summary>
    /// Texts of the Studio, the installer and the Explorer menu. The source text is Portuguese: L.T("Abrir")
    /// returns the translation from i18n/&lt;tag&gt;.json, or the Portuguese text when a language lacks it.
    /// The language comes from HOLO_LANG, then from the choice saved by the Studio or by `holo language set`
    /// (%LOCALAPPDATA%\HOLO\language), then from the Windows display languages, and falls back to Portuguese.
    /// The same rule chooses the language of the CLI and of the site (docs/i18n.md).
    /// </summary>
    internal static class L
    {
        internal static readonly Language[] All = {
            new Language { Tag = "en", Name = "English" },
            new Language { Tag = "zh-Hans", Name = "简体中文" },
            new Language { Tag = "hi", Name = "हिन्दी" },
            new Language { Tag = "es", Name = "Español" },
            new Language { Tag = "ar", Name = "العربية", RightToLeft = true },
            new Language { Tag = "fr", Name = "Français" },
            new Language { Tag = "bn", Name = "বাংলা" },
            new Language { Tag = "pt-BR", Name = "Português" }
        };

        internal const string Source = "pt-BR";
        private static Language current;
        private static Dictionary<string, string> messages = new Dictionary<string, string>();
        private static List<KeyValuePair<string[], string>> engine;

        internal static Language Current
        {
            get {
                if (current == null)
                    Use(Choose(Environment.GetEnvironmentVariable("HOLO_LANG"), Saved, SystemLanguages()));
                return current;
            }
        }

        internal static bool RightToLeft { get { return Current.RightToLeft; } }

        /// <summary>The culture used for numbers and dates, which follows the chosen language.</summary>
        internal static CultureInfo Culture
        {
            get {
                try { return CultureInfo.GetCultureInfo(Current.Tag == "zh-Hans" ? "zh-CN" : Current.Tag); }
                catch (CultureNotFoundException) { return CultureInfo.CurrentCulture; }
            }
        }

        /// <summary>Keeps the Portuguese source text, as the automated checks and screenshots expect.</summary>
        internal static void UseSource() { Use(Find(Source)); }

        internal static Language Find(string tag)
        {
            return All.FirstOrDefault(language => language.Tag == tag);
        }

        /// <summary>
        /// The first supported language of a preference list, such as es-MX or zh-Hant-TW. Only the primary
        /// language counts; Traditional Chinese passes to the next preference.
        /// </summary>
        internal static Language Match(IEnumerable<string> preferences)
        {
            foreach (string raw in preferences) {
                if (string.IsNullOrWhiteSpace(raw))
                    continue;
                string tag = raw.Trim().Split('.', '@')[0].Replace('_', '-').ToLowerInvariant();
                string primary = tag.Split('-')[0];
                string code = primary;
                if (primary == "zh") {
                    if (new[] { "zh-hant", "zh-tw", "zh-hk", "zh-mo" }.Any(prefix => tag == prefix || tag.StartsWith(prefix + "-")))
                        continue;
                    code = "zh-Hans";
                } else if (primary == "pt") {
                    code = "pt-BR";
                }
                Language found = Find(code);
                if (found != null)
                    return found;
            }
            return null;
        }

        internal static Language Choose(string variable, string saved, IEnumerable<string> system)
        {
            if (!string.IsNullOrWhiteSpace(variable))
                return Match(new[] { variable }) ?? Find(Source);
            Language chosen = saved == null ? null : Match(new[] { saved });
            return chosen ?? Match(system) ?? Find(Source);
        }

        /// <summary>The file shared with the CLI and the Explorer menu.</summary>
        internal static string PreferencePath
        {
            get {
                return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "HOLO", "language");
            }
        }

        /// <summary>The saved choice, or null when the Studio follows Windows.</summary>
        internal static string Saved
        {
            get {
                try {
                    if (!File.Exists(PreferencePath))
                        return null;
                    string text = File.ReadAllText(PreferencePath, Encoding.UTF8).Trim();
                    return Match(new[] { text }) == null ? null : text;
                } catch (IOException) {
                    return null;
                } catch (UnauthorizedAccessException) {
                    return null;
                }
            }
        }

        /// <summary>Saves a language for the Studio, the CLI and the Explorer menu; null follows Windows again.</summary>
        internal static void Save(Language language)
        {
            if (language == null) {
                if (File.Exists(PreferencePath))
                    File.Delete(PreferencePath);
                return;
            }
            Directory.CreateDirectory(Path.GetDirectoryName(PreferencePath));
            File.WriteAllText(PreferencePath, language.Tag + "\n", new UTF8Encoding(false));
        }

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        private static extern bool GetUserPreferredUILanguages(uint flags, out uint count, char[] buffer, ref uint length);

        /// <summary>The Windows display languages, in order of preference.</summary>
        internal static IEnumerable<string> SystemLanguages()
        {
            var result = new List<string>();
            try {
                uint count, length = 0;
                const uint ByName = 8;
                if (GetUserPreferredUILanguages(ByName, out count, null, ref length) && length > 0) {
                    var buffer = new char[length];
                    if (GetUserPreferredUILanguages(ByName, out count, buffer, ref length))
                        result.AddRange(new string(buffer).Split(new[] { '\0' }, StringSplitOptions.RemoveEmptyEntries));
                }
            } catch (EntryPointNotFoundException) {
            } catch (DllNotFoundException) {
            }
            result.Add(CultureInfo.CurrentUICulture.Name);
            return result;
        }

        private static void Use(Language language)
        {
            current = language;
            messages = Load("i18n/" + language.Tag + ".json");
            // The texts of the recompiled game menus, shared with the engine (src/reverse/gba/menu-i18n).
            foreach (KeyValuePair<string, string> pair in Load("game/" + language.Tag + ".json"))
                messages[pair.Key] = pair.Value;
            engine = null;
#if !HOLO_SETUP
            MenuText.Translate = T;
            MenuText.RightToLeft = language.RightToLeft;
#endif
        }

        private static Dictionary<string, string> Load(string resource)
        {
            using (Stream stream = Assembly.GetExecutingAssembly().GetManifestResourceStream(resource)) {
                if (stream == null)
                    return new Dictionary<string, string>();
                var serializer = new DataContractJsonSerializer(typeof(Catalog),
                    new DataContractJsonSerializerSettings { UseSimpleDictionaryFormat = true });
                var catalog = (Catalog)serializer.ReadObject(stream);
                return catalog.Messages ?? new Dictionary<string, string>();
            }
        }

        /// <summary>Whether a native speaker still has to review the current language.</summary>
        internal static bool PendingReview
        {
            get {
                if (Current.Tag == Source)
                    return false;
                using (Stream stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("i18n/" + Current.Tag + ".json")) {
                    if (stream == null)
                        return false;
                    var serializer = new DataContractJsonSerializer(typeof(Catalog),
                        new DataContractJsonSerializerSettings { UseSimpleDictionaryFormat = true });
                    var catalog = (Catalog)serializer.ReadObject(stream);
                    string review;
                    return catalog.Meta == null || !catalog.Meta.TryGetValue("review", out review) || review != "reviewed";
                }
            }
        }

        /// <summary>Translates a Portuguese text.</summary>
        internal static string T(string text)
        {
            if (text == null)
                return null;
            if (current == null)
                Use(Current);
            string value;
            return messages.TryGetValue(text, out value) ? value : text;
        }

        /// <summary>Translates the descriptions of a file dialog filter ("Description|*.ext|..."), keeping the patterns.</summary>
        internal static string Filter(string filter)
        {
            string[] parts = filter.Split('|');
            for (int i = 0; i < parts.Length; i += 2)
                parts[i] = T(parts[i]);
            return string.Join("|", parts);
        }

        /// <summary>Translates a Portuguese text with {0}, {1}... and fills in the values.</summary>
        internal static string F(string format, params object[] values)
        {
            return string.Format(Culture, T(format), values);
        }

        /// <summary>A count with the singular or plural text, such as "1 arquivo" or "3 arquivos".</summary>
        internal static string N(long count, string one, string other)
        {
            string format = count == 1 ? one : other;
            return F(format, count.ToString("N0", Culture));
        }

        private static readonly Regex Attribute = new Regex(
            "(?<name>\\b(?:Text|Content|Header|Title|ToolTip|AutomationProperties\\.Name|AutomationProperties\\.HelpText)=\")(?<value>[^\"{][^\"]*)\"");

        /// <summary>Translates the visible attributes of embedded XAML before it is parsed.</summary>
        internal static string Xaml(string xaml)
        {
            if (Current.Tag == Source || messages.Count == 0)
                return xaml;
            return Attribute.Replace(xaml, match => {
                string value = WebUnescape(match.Groups["value"].Value);
                string translated;
                if (!messages.TryGetValue(value, out translated))
                    return match.Value;
                return match.Groups["name"].Value + SecurityElement.Escape(translated) + "\"";
            });
        }

        private static string WebUnescape(string text)
        {
            if (text.IndexOf('&') < 0)
                return text;
            return Regex.Replace(text, "&(#x[0-9a-fA-F]+|#[0-9]+|amp|lt|gt|quot|apos);", match => {
                string entity = match.Groups[1].Value;
                switch (entity) {
                    case "amp": return "&";
                    case "lt": return "<";
                    case "gt": return ">";
                    case "quot": return "\"";
                    case "apos": return "'";
                }
                int code = entity.StartsWith("#x")
                    ? int.Parse(entity.Substring(2), NumberStyles.HexNumber, CultureInfo.InvariantCulture)
                    : int.Parse(entity.Substring(1), CultureInfo.InvariantCulture);
                return char.ConvertFromUtf32(code);
            });
        }

        /// <summary>Lays out a window or element from right to left for Arabic.</summary>
        internal static void Apply(object element)
        {
            var framework = element as FrameworkElement;
            if (framework != null && RightToLeft)
                framework.FlowDirection = FlowDirection.RightToLeft;
        }

        /// <summary>
        /// Translates an English message of the holo engine with the CLI catalogs (src/lang). The Studio reads
        /// the engine in English, so it can recognize its messages, and shows them in the chosen language.
        /// </summary>
        internal static string Engine(string message)
        {
            if (string.IsNullOrEmpty(message) || Current.Tag == "en")
                return message;
            if (engine == null) {
                engine = new List<KeyValuePair<string[], string>>();
                foreach (KeyValuePair<string, string> pair in Load("engine/" + Current.Tag + ".json"))
                    engine.Add(new KeyValuePair<string[], string>(pair.Key.Split(new[] { "{}" }, StringSplitOptions.None), pair.Value));
                engine.Sort((a, b) => b.Key.Sum(piece => piece.Length).CompareTo(a.Key.Sum(piece => piece.Length)));
            }
            return string.Join("\n", message.Split('\n').Select(line => EngineLine(line) ?? line));
        }

        private static string EngineLine(string text)
        {
            foreach (KeyValuePair<string[], string> pair in engine) {
                List<string> found = Captures(pair.Key, text);
                if (found == null)
                    continue;
                string result = pair.Value;
                for (int i = 0; i < found.Count; i++)
                    result = result.Replace("{" + i + "}", found[i]);
                return result;
            }
            int split = text.IndexOf(": ", StringComparison.Ordinal);
            if (split <= 0)
                return null;
            string head = EngineLine(text.Substring(0, split));
            if (head == null)
                return null;
            string tail = text.Substring(split + 2);
            return head + ": " + (EngineLine(tail) ?? tail);
        }

        private static List<string> Captures(string[] pieces, string text)
        {
            if (!text.StartsWith(pieces[0], StringComparison.Ordinal))
                return null;
            string remaining = text.Substring(pieces[0].Length);
            var found = new List<string>();
            for (int i = 1; i < pieces.Length; i++) {
                if (i == pieces.Length - 1) {
                    if (!remaining.EndsWith(pieces[i], StringComparison.Ordinal))
                        return null;
                    found.Add(remaining.Substring(0, remaining.Length - pieces[i].Length));
                    remaining = "";
                } else {
                    int at = remaining.IndexOf(pieces[i], StringComparison.Ordinal);
                    if (at < 0)
                        return null;
                    found.Add(remaining.Substring(0, at));
                    remaining = remaining.Substring(at + pieces[i].Length);
                }
            }
            return remaining.Length == 0 ? found : null;
        }
    }

    /// <summary>
    /// Labels of the classic Explorer submenu "HOLO", written by the installer and rewritten by the Studio
    /// when the language changes. The Windows 11 menu extension reads its labels from HKCU\Software\HOLO\Explorer.
    /// </summary>
    internal static class ExplorerLabels
    {
        private const string Key = @"Software\HOLO\Explorer";
        private const string MenuKey = @"\shell\PedroVitor.Holo";

        /// <summary>The Portuguese label of each verb, by the verb name the installer uses.</summary>
        internal static readonly Dictionary<string, string> Verbs = new Dictionary<string, string> {
            { "Open", "Abrir no HOLO Studio" },
            { "ExtractHere", "Extrair aqui" },
            { "ExtractTo", "Extrair para nova pasta" },
            { "Options", "Adicionar para o arquivo…" },
            { "Quick", "Adicionar para .holo" },
            { "ExtractFree", "Extrair liberando espaço…" },
            { "Mount", "Montar como unidade" },
            { "Snapshot", "Adicionar snapshot…" }
        };

        internal static string Label(string verb) { return L.T(Verbs[verb]); }

        private static IEnumerable<string> MenuPaths
        {
            get {
                yield return @"Software\Classes\*" + MenuKey;
                yield return @"Software\Classes\Directory" + MenuKey;
                foreach (string extension in new[] { ".holo", ".rar", ".zip", ".7z", ".gz" })
                    yield return @"Software\Classes\SystemFileAssociations\" + extension + MenuKey;
            }
        }

        /// <summary>Writes the labels of the menu extension, in the current language.</summary>
        internal static void WriteExtensionLabels()
        {
            using (RegistryKey key = Registry.CurrentUser.CreateSubKey(Key)) {
                key.SetValue("Language", L.Current.Tag);
                key.SetValue("Options", Label("Options"));
                key.SetValue("Quick", Label("Quick"));
                // %s is the name of the new archive, without the extension.
                key.SetValue("QuickNamed", L.F("Adicionar para \"{0}.holo\"", "%s"));
                key.SetValue("Files", L.T("Arquivos"));
            }
        }

        /// <summary>Rewrites the labels of an installed menu when the language changed since they were written.</summary>
        internal static void Refresh(bool force)
        {
            try {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(Key))
                    if (!force && key != null && (key.GetValue("Language") as string) == L.Current.Tag)
                        return;
                bool installed = false;
                foreach (string path in MenuPaths)
                    using (RegistryKey shell = Registry.CurrentUser.OpenSubKey(path + @"\shell", true)) {
                        if (shell == null)
                            continue;
                        installed = true;
                        foreach (string name in shell.GetSubKeyNames()) {
                            string verb = name.Length > 2 ? name.Substring(2) : name;
                            if (!Verbs.ContainsKey(verb))
                                continue;
                            using (RegistryKey item = shell.OpenSubKey(name, true))
                                item.SetValue("", Label(verb));
                        }
                    }
                if (installed)
                    WriteExtensionLabels();
            } catch (UnauthorizedAccessException) {
            } catch (SecurityException) {
            } catch (IOException) {
            }
        }
    }
}
