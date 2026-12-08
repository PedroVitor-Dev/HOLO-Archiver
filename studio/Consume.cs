using System;
using System.Collections.Generic;
using System.IO;
using System.Threading.Tasks;

namespace HoloStudio
{
    /// <summary>
    /// "Extrair liberando espaço": holo unpack-consume extracts a .holo while it cuts the archive, so the
    /// disk needs room for the extracted files only. The run verifies the archive first, keeps a journal
    /// next to it and resumes from the archive alone after any interruption.
    /// </summary>
    internal sealed class SpacePlan
    {
        internal long Output, Archive, Keep, Consume, Reserve;
        internal long? Free;
        internal bool SameVolume;

        /// <summary>A normal extraction, which keeps the archive, fits on the destination volume.</summary>
        internal bool KeepFits { get { return !Free.HasValue || Free.Value >= Keep + Reserve; } }

        /// <summary>An extraction that frees the archive's space fits on the destination volume.</summary>
        internal bool ConsumeFits { get { return !Free.HasValue || Free.Value >= Consume + Reserve; } }

        /// <summary>The plan for extracting into the new folder, or null when the archive cannot be consumed.</summary>
        internal static async Task<SpacePlan> Read(Engine engine, string archive, string destination)
        {
            EngineReply reply = await engine.Run(Paths.Reader("space", archive, destination));
            if (reply.ExitCode != 0)
                return null;
            var values = new Dictionary<string, string>();
            foreach (string line in reply.Output.Split(new[] { '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries)) {
                string[] parts = line.Split('\t');
                if (parts.Length == 2)
                    values[parts[0]] = parts[1];
            }
            long free;
            var plan = new SpacePlan {
                Output = Number(values, "output"), Archive = Number(values, "archive"), Keep = Number(values, "keep"),
                Consume = Number(values, "consume"), Reserve = Number(values, "reserve"),
                SameVolume = Text(values, "same-volume") == "yes",
                Free = long.TryParse(Text(values, "free"), out free) ? (long?)free : null
            };
            // Tests pretend the disk is nearly full to reach the suggestion.
            long forced;
            if (long.TryParse(Environment.GetEnvironmentVariable("HOLO_TEST_FREE_BYTES"), out forced))
                plan.Free = forced;
            return plan;
        }

        private static string Text(Dictionary<string, string> values, string key)
        {
            string value;
            return values.TryGetValue(key, out value) ? value : "";
        }

        private static long Number(Dictionary<string, string> values, string key)
        {
            long value;
            if (!long.TryParse(Text(values, key), out value))
                throw new IOException(L.F("O motor HOLO não informou o espaço necessário ({0}).", key));
            return value;
        }
    }

    internal static class Consume
    {
        /// <summary>Whether an extraction of this archive stopped part-way and must be continued.</summary>
        internal static bool Pending(string archive)
        {
            return File.Exists(archive + ".unpacking");
        }

        /// <summary>Extracts into the new folder, or continues the pending run when destination is null.</summary>
        internal static async Task<string> Run(Engine engine, string archive, string destination, IProgress<EngineProgress> progress)
        {
            string[] args = destination == null ? Paths.Reader("unpack-consume", archive)
                : Paths.Reader("unpack-consume", archive, destination);
            EngineReply reply = await engine.Run(progress, args);
            if (reply.ExitCode != 0)
                throw new IOException(Explain(reply.Error));
            return destination ?? Destination(reply.Output);
        }

        /// <summary>The folder a pending run publishes into, which it prints first.</summary>
        internal static string Destination(string output)
        {
            using (var reader = new StringReader(output ?? ""))
                return reader.ReadLine();
        }

        internal static string Explain(string error)
        {
            string text = Studio.Clean(error), raw = error ?? "";
            if (raw.IndexOf("snapshots", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("Este .holo guarda snapshots, que seriam perdidos ao extrair liberando espaço. Extraia normalmente para manter o histórico.");
            if (raw.IndexOf("is damaged", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("O .holo tem danos. Nada foi alterado. Extraia normalmente, o que repara os dados, ou grave uma cópia com Reparar antes.");
            if (raw.IndexOf("format 0.7 or 0.8", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("Este .holo usa um formato antigo. Extraia normalmente; a extração que libera espaço exige o formato 0.7 ou 0.8.");
            if (raw.IndexOf("not enough free space", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("Não há espaço livre suficiente nem para extrair liberando espaço. Libere espaço no disco e tente de novo; nada foi perdido.");
            if (raw.IndexOf("changed after the extraction started", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("Uma parte do .holo mudou ou se danificou durante a extração. Ela parou sem apagar mais nada; os arquivos já extraídos estão na pasta oculta ao lado do destino.");
            if (raw.IndexOf("interrupted extraction", StringComparison.OrdinalIgnoreCase) >= 0)
                return L.T("Este .holo já tem uma extração em andamento para outra pasta. Use Continuar a extração.");
            return text;
        }

        internal static string Size(long bytes)
        {
            return Format.Bytes((ulong)Math.Max(0, bytes));
        }
    }
}
