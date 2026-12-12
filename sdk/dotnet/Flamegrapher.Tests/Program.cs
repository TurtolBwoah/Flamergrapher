// Smoke test: writes a file and, when FLAMEGRAPHER points at the binary, checks it reads back.
using System;
using System.Diagnostics;
using System.IO;
using Flamegrapher;

var p = new Profile("dotnet test", "all steps");
var n = p.AddStack(new[] { "app", "Program.cs" }, 1_500_000_000);
p.SetDetail(n, "csc Program.cs");
p.SetCategory(p.Child(n, "System.IO"), "io");
using (p.Span("outer")) using (p.Span("inner")) { }
var bytes = p.ToBytes();
if (bytes[0] != 'F' || bytes[4] != 1) { Console.Error.WriteLine("bad header"); return 1; }
var dir = Directory.CreateTempSubdirectory().FullName;
var file = Path.Combine(dir, "t.flamegraph");
p.Write(file);
var cli = Environment.GetEnvironmentVariable("FLAMEGRAPHER");
if (cli != null)
{
    var proc = Process.Start(new ProcessStartInfo(cli, $"info \"{file}\"") { RedirectStandardOutput = true })!;
    var output = proc.StandardOutput.ReadToEnd();
    proc.WaitForExit();
    Console.Write(output);
    if (proc.ExitCode != 0 || !output.Contains("dotnet test") || !output.Contains("3 steps")) { Console.Error.WriteLine("viewer check failed"); return 1; }
}
Console.WriteLine("ok");
return 0;
