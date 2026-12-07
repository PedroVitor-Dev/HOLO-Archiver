using System;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;

namespace HoloStudio
{
    internal enum CoverPlatform { Gba, N64, GameCube, Wii, Ps3 }

    internal sealed class GameCoverIdentity
    {
        internal readonly CoverPlatform Platform;
        internal readonly string Code;

        private GameCoverIdentity(CoverPlatform platform, string code)
        {
            Platform = platform;
            Code = code;
        }

        internal static GameCoverIdentity Gba(string code)
        {
            return Create(CoverPlatform.Gba, code, @"\A[A-Z0-9]{4}\z");
        }

        internal static GameCoverIdentity N64(string code)
        {
            return code != null && code.Length == 4
                ? Create(CoverPlatform.N64, code.Substring(1), @"\A[A-Z0-9]{3}\z") : null;
        }

        internal static GameCoverIdentity ReadLocal(RecompileSource source)
        {
            if (source.Entry != null) return null;
            if (Directory.Exists(source.Path)) {
                var sfo = Path.Combine(source.Path, "PS3_GAME", "PARAM.SFO");
                if (!File.Exists(sfo)) sfo = Path.Combine(source.Path, "PARAM.SFO");
                return File.Exists(sfo) ? ReadPs3(ReadBytes(sfo, 65537)) : null;
            }

            string extension = Path.GetExtension(source.Path).ToLowerInvariant();
            switch (extension) {
                case ".z64": case ".n64": case ".v64": case ".rom":
                    return ReadN64(ReadBytes(source.Path, 64));
                case ".gcm": case ".iso":
                    return ReadNintendoDisc(ReadBytes(source.Path, 32));
                default:
                    return null;
            }
        }

        private static GameCoverIdentity ReadN64(byte[] header)
        {
            if (header.Length < 64) return null;
            int order;
            switch (BigEndian(header, 0)) {
                case 0x80371240: order = 0; break;
                case 0x37804012: order = 1; break;
                case 0x40123780: order = 3; break;
                default: return null;
            }
            // The country byte is part of the cartridge ID.
            return N64(Encoding.ASCII.GetString(new[] {
                header[0x3b ^ order], header[0x3c ^ order], header[0x3d ^ order], header[0x3e ^ order]
            }));
        }

        private static GameCoverIdentity ReadNintendoDisc(byte[] header)
        {
            if (header.Length < 32) return null;
            CoverPlatform platform;
            if (BigEndian(header, 24) == 0x5d1c9ea3) platform = CoverPlatform.Wii;
            else if (BigEndian(header, 28) == 0xc2339f3d) platform = CoverPlatform.GameCube;
            else return null;
            return Create(platform, Encoding.ASCII.GetString(header, 0, 6), @"\A[A-Z0-9]{6}\z");
        }

        private static GameCoverIdentity ReadPs3(byte[] sfo)
        {
            if (sfo.Length < 20 || sfo.Length > 65536 || BigEndian(sfo, 0) != 0x00505346) return null;
            uint keys = BitConverter.ToUInt32(sfo, 8);
            uint values = BitConverter.ToUInt32(sfo, 12);
            uint entries = BitConverter.ToUInt32(sfo, 16);
            if (entries > 128 || keys < 20 + entries * 16 || values < keys || values > sfo.Length) return null;
            for (int i = 0; i < entries; i++) {
                int entry = 20 + i * 16;
                int key = (int)keys + BitConverter.ToUInt16(sfo, entry);
                if (key + 9 > values || Encoding.ASCII.GetString(sfo, key, 9) != "TITLE_ID\0") continue;
                uint length = BitConverter.ToUInt32(sfo, entry + 4);
                uint offset = BitConverter.ToUInt32(sfo, entry + 12);
                if (length < 9 || length > 10 || (ulong)values + offset + length > (ulong)sfo.Length) return null;
                return Create(CoverPlatform.Ps3, Encoding.ASCII.GetString(sfo, (int)(values + offset), 9), @"\A[A-Z]{4}[0-9]{5}\z");
            }
            return null;
        }

        private static GameCoverIdentity Create(CoverPlatform platform, string code, string pattern)
        {
            return code != null && Regex.IsMatch(code, pattern, RegexOptions.CultureInvariant)
                ? new GameCoverIdentity(platform, code) : null;
        }

        private static uint BigEndian(byte[] data, int offset)
        {
            return (uint)data[offset] << 24 | (uint)data[offset + 1] << 16 | (uint)data[offset + 2] << 8 | data[offset + 3];
        }

        private static byte[] ReadBytes(string path, int count)
        {
            using (var reader = new BinaryReader(File.OpenRead(path)))
                return reader.ReadBytes(count);
        }
    }
}
