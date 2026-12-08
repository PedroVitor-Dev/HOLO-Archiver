using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Imaging;

namespace HoloStudio
{
    /// <summary>Windows shell integration: file type names, system icons and the folder picker.</summary>
    internal static class Shell
    {
        private const uint FileAttributeDirectory = 0x10, FileAttributeNormal = 0x80;
        private const uint ShgfiIcon = 0x100, ShgfiSmallIcon = 0x1, ShgfiTypeName = 0x400, ShgfiUseFileAttributes = 0x10;

#pragma warning disable 0649
        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
        private struct ShellFileInfo
        {
            public IntPtr Icon;
            public int IconIndex;
            public uint Attributes;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string DisplayName;
            [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 80)] public string TypeName;
        }
#pragma warning restore 0649

        [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr SHGetFileInfo(string path, uint attributes, ref ShellFileInfo info, uint size, uint flags);

        [DllImport("user32.dll")]
        private static extern bool DestroyIcon(IntPtr icon);

        private static readonly Dictionary<string, ImageSource> icons = new Dictionary<string, ImageSource>();
        private static readonly Dictionary<string, string> types = new Dictionary<string, string>();

        private static string Key(string name, bool directory)
        {
            if (directory)
                return "<folder>";
            string extension = Path.GetExtension(name);
            return string.IsNullOrEmpty(extension) ? "<file>" : extension.ToLowerInvariant();
        }

        private static string Probe(string key)
        {
            return key == "<folder>" ? "pasta" : key == "<file>" ? "arquivo" : "arquivo" + key;
        }

        internal static ImageSource Icon(string name, bool directory, bool large)
        {
            string key = Key(name, directory) + (large ? "|large" : "");
            ImageSource icon;
            if (icons.TryGetValue(key, out icon))
                return icon;
            var info = new ShellFileInfo();
            uint flags = ShgfiIcon | ShgfiUseFileAttributes | (large ? 0u : ShgfiSmallIcon);
            IntPtr result = SHGetFileInfo(Probe(Key(name, directory)), directory ? FileAttributeDirectory : FileAttributeNormal,
                ref info, (uint)Marshal.SizeOf(typeof(ShellFileInfo)), flags);
            if (result != IntPtr.Zero && info.Icon != IntPtr.Zero) {
                try {
                    BitmapSource bitmap = Imaging.CreateBitmapSourceFromHIcon(info.Icon, Int32Rect.Empty,
                        BitmapSizeOptions.FromEmptyOptions());
                    bitmap.Freeze();
                    icon = bitmap;
                } finally { DestroyIcon(info.Icon); }
            }
            icons[key] = icon;
            return icon;
        }

        internal static string TypeName(string name, bool directory)
        {
            string key = Key(name, directory);
            string type;
            if (types.TryGetValue(key, out type))
                return type;
            var info = new ShellFileInfo();
            IntPtr result = SHGetFileInfo(Probe(key), directory ? FileAttributeDirectory : FileAttributeNormal, ref info,
                (uint)Marshal.SizeOf(typeof(ShellFileInfo)), ShgfiTypeName | ShgfiUseFileAttributes);
            type = result != IntPtr.Zero && !string.IsNullOrEmpty(info.TypeName) ? info.TypeName
                : directory ? L.T("Pasta de arquivos") : key == "<file>" ? L.T("Arquivo") : L.F("Arquivo {0}", key.Substring(1).ToUpperInvariant());
            types[key] = type;
            return type;
        }

        internal static void Reveal(string path)
        {
            Process.Start("explorer.exe", "/select,\"" + path + "\"");
        }

        internal static void OpenFolder(string path)
        {
            Process.Start("explorer.exe", "\"" + path + "\"");
        }

        internal static void OpenDocument(string path)
        {
            Process.Start(new ProcessStartInfo(path) { UseShellExecute = true });
        }

        [ComImport, Guid("DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7")]
        private class FileOpenDialogCom { }

        [ComImport, Guid("42f85136-db7e-439c-85f1-e4075d135fc8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IFileDialog
        {
            [PreserveSig] int Show(IntPtr parent);
            void SetFileTypes(uint count, IntPtr filters);
            void SetFileTypeIndex(uint index);
            void GetFileTypeIndex(out uint index);
            void Advise(IntPtr events, out uint cookie);
            void Unadvise(uint cookie);
            void SetOptions(uint options);
            void GetOptions(out uint options);
            void SetDefaultFolder(IShellItem item);
            void SetFolder(IShellItem item);
            void GetFolder(out IShellItem item);
            void GetCurrentSelection(out IShellItem item);
            void SetFileName([MarshalAs(UnmanagedType.LPWStr)] string name);
            void GetFileName([MarshalAs(UnmanagedType.LPWStr)] out string name);
            void SetTitle([MarshalAs(UnmanagedType.LPWStr)] string title);
            void SetOkButtonLabel([MarshalAs(UnmanagedType.LPWStr)] string text);
            void SetFileNameLabel([MarshalAs(UnmanagedType.LPWStr)] string label);
            void GetResult(out IShellItem item);
            void AddPlace(IShellItem item, int place);
            void SetDefaultExtension([MarshalAs(UnmanagedType.LPWStr)] string extension);
            void Close(int result);
            void SetClientGuid(ref Guid guid);
            void ClearClientData();
            void SetFilter(IntPtr filter);
        }

        [ComImport, Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IShellItem
        {
            void BindToHandler(IntPtr context, ref Guid handler, ref Guid interfaceId, out IntPtr result);
            void GetParent(out IShellItem parent);
            void GetDisplayName(uint form, [MarshalAs(UnmanagedType.LPWStr)] out string name);
            void GetAttributes(uint mask, out uint attributes);
            void Compare(IShellItem other, uint hint, out int order);
        }

        [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
        private static extern void SHCreateItemFromParsingName(string path, IntPtr context, ref Guid interfaceId,
            out IShellItem item);

        /// <summary>Shows the modern Windows folder picker. Returns null when cancelled.</summary>
        internal static string PickFolder(Window owner, string title, string initial)
        {
            var dialog = (IFileDialog)new FileOpenDialogCom();
            try {
                const uint pickFolders = 0x20, forceFileSystem = 0x40, pathMustExist = 0x800;
                dialog.SetOptions(pickFolders | forceFileSystem | pathMustExist);
                dialog.SetTitle(title);
                string folder = initial;
                while (!string.IsNullOrEmpty(folder) && !Directory.Exists(folder))
                    folder = Path.GetDirectoryName(folder);
                if (!string.IsNullOrEmpty(folder)) {
                    Guid shellItem = typeof(IShellItem).GUID;
                    IShellItem item;
                    try {
                        SHCreateItemFromParsingName(folder, IntPtr.Zero, ref shellItem, out item);
                        dialog.SetFolder(item);
                    } catch (COMException) { } catch (FileNotFoundException) { }
                }
                IntPtr handle = owner == null ? IntPtr.Zero : new WindowInteropHelper(owner).Handle;
                if (dialog.Show(handle) != 0)
                    return null;
                IShellItem result;
                dialog.GetResult(out result);
                string path;
                result.GetDisplayName(0x80058000, out path);
                return path;
            } finally { Marshal.ReleaseComObject(dialog); }
        }
    }
}
