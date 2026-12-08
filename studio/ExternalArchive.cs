using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;

namespace HoloStudio
{
    /// <summary>
    /// Runs the compatibility engine. Older Windows builds can still use their system tar.exe.
    /// </summary>
    internal static class ExternalArchive
    {
        private static readonly string[] Extensions = {
            ".rar", ".r00", ".zip", ".zipx", ".7z", ".7z.001", ".zip.001", ".zst",
            ".tar", ".gz", ".tgz", ".bz2", ".tbz", ".tbz2", ".xz", ".txz", ".lzma", ".lz4", ".z",
            ".iso", ".img", ".dmg", ".vhd", ".vhdx", ".vmdk", ".vdi", ".qcow2", ".wim", ".esd",
            ".cab", ".msi", ".nsis", ".deb", ".rpm", ".apk", ".jar", ".xpi", ".epub", ".docx", ".xlsx",
            ".arj", ".lzh", ".lha", ".ace", ".uue", ".cpio", ".chm", ".xar"
        };

        internal static string Filter { get { return "*.holo;" + string.Join(";", Extensions.Select(extension => "*" + extension)); } }

        internal static bool Is(string path)
        {
            return Extensions.Any(extension => path.EndsWith(extension, StringComparison.OrdinalIgnoreCase));
        }

        private static string Tool
        {
            get { return Path.Combine(Environment.SystemDirectory, "tar.exe"); }
        }

        /// <summary>Extracts every entry of the archive into a new folder at output.</summary>
        internal static async Task Extract(Engine engine, string archive, string output, IProgress<EngineProgress> progress = null)
        {
            if (!File.Exists(archive))
                throw new IOException(L.F("O arquivo não existe mais: {0}", archive));
            EngineReply compat = await engine.Run(progress, "compat", "extract", archive, output);
            if (compat.ExitCode == 0)
                return;
            if (!compat.Error.Contains("archiveint.dll") || !File.Exists(Tool))
                throw new IOException(Studio.Clean(compat.Error));
            if (string.Equals(Path.GetExtension(archive), ".rar", StringComparison.OrdinalIgnoreCase))
                CheckComplete(archive);
            Directory.CreateDirectory(output);
            EngineReply reply = await engine.RunTool(Tool, "-x", "-f", archive, "-C", output);
            if (reply.ExitCode != 0)
                throw new IOException(Explain(reply.Error));
            if (!Directory.EnumerateFileSystemEntries(output).Any())
                throw new IOException(L.T("O arquivo compactado não tem nenhum item para extrair."));
            RejectLinks(output);
        }

        private static void RejectLinks(string directory)
        {
            var pending = new System.Collections.Generic.Stack<string>();
            pending.Push(directory);
            while (pending.Count != 0) {
                foreach (string entry in Directory.EnumerateFileSystemEntries(pending.Pop())) {
                    FileAttributes attributes = File.GetAttributes(entry);
                    if ((attributes & FileAttributes.ReparsePoint) != 0)
                        throw new IOException(L.T("A extração de arquivos com links não é suportada."));
                    if ((attributes & FileAttributes.Directory) != 0)
                        pending.Push(entry);
                }
            }
        }

        /// <summary>Extracts into a new folder at destination, which must not exist yet.</summary>
        internal static async Task ExtractNew(Engine engine, string archive, string destination,
            IProgress<EngineProgress> progress = null)
        {
            if (Files.Exists(destination))
                throw new IOException(L.F("O destino já existe: {0}", destination));
            string staging = Files.CreateStaging(Path.GetDirectoryName(destination));
            try {
                string output = Path.Combine(staging, "output");
                await Extract(engine, archive, output, progress);
                string[] items = Directory.GetFileSystemEntries(output);
                string root = items.Length == 1 && Directory.Exists(items[0]) &&
                    string.Equals(Path.GetFileName(items[0]), Files.FolderStem(archive), StringComparison.OrdinalIgnoreCase)
                    ? items[0] : output;
                Directory.Move(root, destination);
            } finally { Files.DeleteStaging(staging); }
        }

        private static readonly byte[] Rar5Signature = { 0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00 };

        /// <summary>
        /// The Windows tar.exe spins forever on a RAR5 file cut short, so a RAR5 archive must end with its
        /// end-of-archive block: CRC32, size 3, type 5, header flags and end flags. Archives with encrypted
        /// headers hide that block and fail inside tar.exe right away, as do older RAR formats.
        /// </summary>
        private static void CheckComplete(string archive)
        {
            using (var stream = new FileStream(archive, FileMode.Open, FileAccess.Read, FileShare.Read)) {
                var head = new byte[32];
                int read = ReadFully(stream, head);
                // RAR 1.5-4.x: signature, then the main header with CRC16, type 0x73 and flags, where bit 0 marks a volume.
                if (read >= 12 && head.Take(Rar4Signature.Length).SequenceEqual(Rar4Signature)) {
                    if (head[9] == 0x73 && (head[10] & 1) != 0)
                        throw new IOException(Volumes);
                    return;
                }
                if (read < Rar5Signature.Length || !head.Take(Rar5Signature.Length).SequenceEqual(Rar5Signature))
                    return;
                // The first block after the signature: CRC32, then size, type and flags as vints. Type 4 means the
                // headers are encrypted. Type 1 is the main header, whose archive flags mark a volume in bit 0.
                int position = Rar5Signature.Length + 4;
                long size = Vint(head, read, ref position), type = Vint(head, read, ref position);
                if (size < 0 || type == 4)
                    return;
                if (type == 1) {
                    long flags = Vint(head, read, ref position);
                    if (flags >= 0 && (flags & 1) != 0) Vint(head, read, ref position);
                    if (flags >= 0 && (flags & 2) != 0) Vint(head, read, ref position);
                    long archiveFlags = flags < 0 ? -1 : Vint(head, read, ref position);
                    // The Windows tar.exe reads past a volume without the next parts and reports success.
                    if (archiveFlags > 0 && (archiveFlags & 1) != 0)
                        throw new IOException(Volumes);
                }
                if (stream.Length < Rar5Signature.Length + 16)
                    throw new IOException(Incomplete);
                var tail = new byte[8];
                stream.Seek(-tail.Length, SeekOrigin.End);
                ReadFully(stream, tail);
                var body = new byte[] { tail[4], tail[5], tail[6], tail[7] };
                uint stored = BitConverter.ToUInt32(tail, 0);
                if (body[0] != 3 || body[1] != 5 || Crc32(body) != stored)
                    throw new IOException(Incomplete);
            }
        }

        private static readonly byte[] Rar4Signature = { 0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00 };

        private static string Volumes { get { return L.T(VolumesText); } }
        private const string VolumesText = "Este .rar é parte de um arquivo dividido em volumes (.part1.rar, .part2.rar…), que o HOLO ainda não extrai. Nada foi extraído.";

        private static string Incomplete { get { return L.T(IncompleteText); } }
        private const string IncompleteText = "O arquivo .rar está incompleto ou danificado: falta o final do arquivo. Nada foi extraído.";

        /// <summary>Reads a RAR5 variable-length integer, or returns -1 past the buffer.</summary>
        private static long Vint(byte[] buffer, int length, ref int position)
        {
            long value = 0;
            for (int shift = 0; position < length && shift < 63; shift += 7) {
                byte part = buffer[position++];
                value |= (long)(part & 0x7F) << shift;
                if ((part & 0x80) == 0)
                    return value;
            }
            return -1;
        }

        private static int ReadFully(Stream stream, byte[] buffer)
        {
            int total = 0, read;
            while (total < buffer.Length && (read = stream.Read(buffer, total, buffer.Length - total)) > 0)
                total += read;
            return total;
        }

        private static uint Crc32(byte[] data)
        {
            uint crc = 0xFFFFFFFF;
            foreach (byte value in data) {
                crc ^= value;
                for (int bit = 0; bit < 8; bit++)
                    crc = (crc & 1) != 0 ? (crc >> 1) ^ 0xEDB88320 : crc >> 1;
            }
            return ~crc;
        }

        private static string Explain(string error)
        {
            string text = (error ?? "").Trim();
            if (text.IndexOf("encrypt", StringComparison.OrdinalIgnoreCase) >= 0
                || text.IndexOf("passphrase", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("Arquivos protegidos por senha ainda não são suportados. Use o programa que criou o arquivo para extraí-lo.");
            if (text.IndexOf("multivolume", StringComparison.OrdinalIgnoreCase) >= 0
                || text.IndexOf("multi-volume", StringComparison.OrdinalIgnoreCase) >= 0)
                return Volumes;
            if (text.IndexOf("Unrecognized archive format", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("O extrator do Windows não reconheceu este arquivo.");
            if (text.IndexOf("checksum", StringComparison.OrdinalIgnoreCase) >= 0
                || text.IndexOf("CRC", StringComparison.Ordinal) >= 0 || text.IndexOf("Truncated", StringComparison.OrdinalIgnoreCase) >= 0
                || text.IndexOf("Damaged", StringComparison.OrdinalIgnoreCase) >= 0 || text.IndexOf("corrupt", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("O arquivo compactado está danificado. Nada foi extraído.");
            string first = text.Split('\n')[0].Trim();
            if (first.StartsWith("tar.exe: ", StringComparison.Ordinal))
                first = first.Substring(9);
            return first.Length == 0 ? L.T("O extrator do Windows falhou sem detalhes.") : L.F("O extrator do Windows falhou: {0}", first);
        }
    }
}
