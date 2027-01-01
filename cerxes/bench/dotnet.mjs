// SPDX-License-Identifier: AGPL-3.0-or-later
//
// CErXes on .NET: bench/CerxesMain.rgr through `rgrc -l=csharp`, then
// `dotnet build -c Release` (.NET 8 or later). Answers the path of the built
// program (bin/cerxes_main_cs/cerxes), which takes the same arguments as the
// C++ and Go builds.
import fs from "fs";
import os from "os";
import path from "path";
import { spawnSync } from "child_process";
import { compile } from "../../scripts/compiler.mjs";

const CSPROJ = `<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup>
    <OutputType>Exe</OutputType>
    <TargetFramework>net$VER</TargetFramework>
    <AssemblyName>cerxes</AssemblyName>
    <Nullable>disable</Nullable>
    <ImplicitUsings>disable</ImplicitUsings>
    <InvariantGlobalization>true</InvariantGlobalization>
    <ServerGarbageCollector>false</ServerGarbageCollector>
    <TieredPGO>true</TieredPGO>
    <NoWarn>$(NoWarn);CS0162;CS0168;CS0169;CS0219;CS0414;CS0649;CS0108;CS0114;CS1717;CS8981</NoWarn>
  </PropertyGroup>
</Project>
`;

export function buildDotnet(binDir, rebuild) {
  const out = path.resolve(binDir, "cerxes_main_cs");
  const exe = path.join(out, "cerxes");
  if (!rebuild && fs.existsSync(exe)) return exe;
  const v = spawnSync("dotnet", ["--version"], { encoding: "utf8" });
  if (v.status !== 0) throw new Error("no dotnet on PATH");
  const ver = v.stdout.trim().split(".").slice(0, 2).join(".");
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "cerxes-cs-"));
  compile(["-l=csharp", "cerxes/bench/CerxesMain.rgr", "-d=" + dir, "-o=cerxes_main.cs"]);
  fs.writeFileSync(path.join(dir, "cerxes.csproj"), CSPROJ.replace("$VER", ver));
  // a fresh output folder: MSBuild can keep an older copy there
  fs.rmSync(out, { recursive: true, force: true });
  const r = spawnSync("dotnet", ["build", "-c", "Release", "-nologo", "-v", "q", "-o", out], {
    cwd: dir,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  if (r.status !== 0) throw new Error("dotnet build\n" + (r.stdout + r.stderr).slice(-3000));
  return exe;
}
