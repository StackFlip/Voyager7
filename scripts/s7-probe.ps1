param([string]$mode="main")
$ErrorActionPreference='Stop'
$base='C:\v7\s7'
try {
 Set-Content "$base\session.txt" "OS=$([Environment]::OSVersion.Version) session=$([Diagnostics.Process]::GetCurrentProcess().SessionId) user=$([Environment]::UserName) mode=$mode"
 # Isolated, deterministic tree: 10,000 files across 100 directories.
 if (!(Test-Path "$base\tree\d99\f99.txt")) {
  for($d=0;$d -lt 100;$d++) {
   $dir="$base\tree\d$d";[IO.Directory]::CreateDirectory($dir)|Out-Null
   for($f=0;$f -lt 100;$f++){[IO.File]::WriteAllText("$dir\f$f.txt",'s7')}
  }
 }
 $p=Start-Process "$base\probe.exe" -ArgumentList ("--"+$mode) -PassThru
 if (!$p.WaitForExit(600000)) { & taskkill.exe /pid $p.Id /t /f;throw 'probe timeout' }
 Add-Content "$base\session.txt" "exit=$($p.ExitCode)"
} catch { Add-Content "$base\session.txt" "ERROR $_" }
