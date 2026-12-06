using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Threading.Tasks;
using System.Windows.Controls;

namespace HoloStudio
{
    internal sealed partial class ReverseWorkspace
    {
        private void WireProgram()
        {
            Find<TabItem>("ProgramTab").IsEnabled = false;
            Find<Button>("ProgramCompilerBrowse").Click += (s, e) => BrowseCompiler(Find<TextBox>("ProgramCompiler"));
            Find<Button>("ProgramPlan").Click += async (s, e) => await AnalyzeProgram("plan");
            Find<Button>("ProgramIr").Click += async (s, e) => await AnalyzeProgram("ir");
            Find<Button>("ProgramSaveC").Click += async (s, e) =>
                await ExportProgram("source", "Salvar programa em C", "Código C|*.c", "programa.c");
            Find<Button>("ProgramSaveLlvm").Click += async (s, e) =>
                await ExportProgram("llvm", "Salvar LLVM IR", "LLVM IR|*.ll", "programa.ll");
            Find<Button>("ProgramBuild").Click += async (s, e) =>
                await ExportProgram("build", "Salvar executável nativo", "Executável Windows|*.exe", "programa.exe");
        }

        private void BrowseCompiler(TextBox destination)
        {
            var picker = new OpenFileDialog {
                Title = "Escolha um compilador instalado",
                Filter = "Clang ou MSVC|clang*.exe;cl.exe"
            };
            if (picker.ShowDialog(window) == true)
                destination.Text = picker.FileName;
        }

        private Task AnalyzeProgram(string verb)
        {
            return Work("Descobrindo o fluxo do programa…", async () => {
                var output = Find<TextBox>("ProgramContent");
                output.Clear();
                output.Text = await ReadProgram(verb, null);
                status.Text = "Análise estática concluída.";
            });
        }

        private async Task ExportProgram(string verb, string title, string filter, string name)
        {
            string location = Save(title, filter, name);
            if (location == null) return;
            await Work(verb == "source" ? "Traduzindo o programa para C…" : "Compilando o programa…", async () => {
                await ReadProgram(verb, location);
                status.Text = "Arquivo gerado em " + location;
            });
        }

        private Task<string> ReadProgram(string verb, string destination)
        {
            var args = new List<string> { "reverse", "program", verb, path };
            if (destination != null)
                args.Add(destination);
            if (Find<CheckBox>("ProgramMapElf").IsChecked == true)
                args.Add("--map-elf");
            string start = Find<TextBox>("ProgramAddress").Text.Trim();
            if (start.Length != 0)
                args.AddRange(new[] { "--address", start });
            string targets = Find<TextBox>("ProgramTargets").Text;
            foreach (string target in targets.Split((char[])null, StringSplitOptions.RemoveEmptyEntries))
                args.AddRange(new[] { "--target-address", target });
            string compiler = Find<TextBox>("ProgramCompiler").Text.Trim();
            if (compiler.Length != 0 && (verb == "build" || verb == "llvm"))
                args.AddRange(new[] { "--compiler", compiler });
            return ReadReverse(args);
        }
    }
}
