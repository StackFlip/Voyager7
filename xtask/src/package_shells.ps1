$ErrorActionPreference = 'Stop'
$base = 'C:\v7\package'
function Run($file, $arguments) {
 $info = New-Object Diagnostics.ProcessStartInfo
 $info.FileName = $file; $info.Arguments = $arguments; $info.UseShellExecute = $false
 $p = [Diagnostics.Process]::Start($info)
 if (!$p.WaitForExit(60000)) { $p.Kill(); $p.WaitForExit(); throw "FAIL shell timeout: $file" }
 if ($p.ExitCode -ne 0) { throw "FAIL shell status $($p.ExitCode): $file" }
}
try {
 Run "$base\git.7z.exe" "-y -o$base\git"
 Add-Type -AssemblyName System.IO.Compression.FileSystem
 [IO.Compression.ZipFile]::ExtractToDirectory("$base\nu.zip", "$base\nu")
 New-Item -ItemType Directory -Force "$base\installed" | Out-Null
 Copy-Item "$target\voyager7.exe" "$base\installed\voyager7.exe"
 Copy-Item "$target\voyager7.com" "$base\installed\voyager7.com"
 Copy-Item "$base\resolve-probe.exe" "$base\installed\v7-resolve.exe"
 Copy-Item "$base\resolve-probe.exe" "$base\installed\v7-resolve.com"
 $env:PATH = "$base\installed;$base\git\usr\bin;$env:PATH"
 Run "$base\git\bin\bash.exe" "--noprofile --norc /c/v7/package/check.sh conhost"
 Run "$base\git\usr\bin\mintty.exe" "-h never -w hide -e /usr/bin/bash --noprofile --norc /c/v7/package/check.sh mintty"
 $nu = @(Get-ChildItem "$base\nu" -Filter nu.exe -Recurse)[0].FullName
 Run $nu "--no-config-file $base\check.nu"
 foreach ($mode in @('conhost','mintty')) {
  Check ((Get-Content "$base\$mode.log") -match "PASS $mode") "$mode Bash suite"
  Add-Content $report (Get-Content "$base\$mode.log")
 }
 Check ((Get-Content "$base\nu-version.txt") -match 'Voyager7') 'Nushell version'
 Check ((Get-Content "$base\nu-help.txt") -match 'Usage') 'Nushell help'
 Check ((Get-Content "$base\nu-pipe.txt") -match 'Voyager7') 'Nushell pipe'
 Check ((Get-Content "$base\nu.log") -match 'PASS Nushell') 'Nushell suite'
 Add-Content $report (Get-Content "$base\nu-resolution.txt")
 Add-Content $report (Get-Content "$base\nu-which.txt")
} finally {
 foreach ($folder in @('git','nu','installed')) { if (Test-Path "$base\$folder") { Remove-Item -Recurse -Force "$base\$folder" } }
 foreach ($archive in @('git.7z.exe','nu.zip')) { if (Test-Path "$base\$archive") { Remove-Item -Force "$base\$archive" } }
}
