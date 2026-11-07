$ErrorActionPreference = 'Stop'
$base = 'C:\v7\package'
function Run($file, $arguments) {
 $info = New-Object Diagnostics.ProcessStartInfo
 $info.FileName = $file; $info.Arguments = $arguments; $info.UseShellExecute = $false; $info.RedirectStandardError = $true; $info.StandardErrorEncoding = [Text.Encoding]::UTF8
 $unpack = $file.EndsWith('git.7z.exe')
 $info.RedirectStandardOutput = $unpack
 $p = [Diagnostics.Process]::Start($info)
 $errors = $p.StandardError.ReadToEndAsync()
 if ($unpack) { $output = $p.StandardOutput.ReadToEndAsync() }
 $limit = 60000; if ($unpack) { $limit = 180000 }
 $timedOut = !$p.WaitForExit($limit)
 if ($timedOut) { $p.Kill(); $p.WaitForExit() }
 if ($errors.Wait(2000)) { $text = $errors.Result; if ($text) { Log $text } }
 if ($unpack -and $output.Wait(2000)) { Set-Content -Encoding UTF8 "$base\unpack.log" $output.Result }
 if ($timedOut) { throw "FAIL shell timeout: $file" }
 if ($p.ExitCode -ne 0) { throw "FAIL shell status $($p.ExitCode): $file; $text" }
}
$env:NO_COLOR = '1'
$completed = $false
try {
 Check ((Get-FileHash "$base\git.7z.exe" -Algorithm SHA256).Hash -eq 'f5764d546ff9a2511b50ec4e20424c5f4669de1695abc3fa4128e7f7d4a7b2cd') 'Portable Git guest SHA-256'
 Check ((Get-FileHash "$base\nu.zip" -Algorithm SHA256).Hash -eq '9e349288ce5b17ca514e0b3aeab64f50919a1a713c27c9e28c902c2cc7df50cf') 'Nushell guest SHA-256'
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
 $extensions = $env:PATHEXT
 try {
  $env:PATHEXT = '.EXE;.COM;.BAT;.CMD'
  Run $nu "-n -c `"^v7-resolve | save -f C:\v7\package\nu-resolution-reversed.txt`""
 } finally { $env:PATHEXT = $extensions }
 Log "Nushell reversed PATHEXT resolver: $(Get-Content "$base\nu-resolution-reversed.txt")"
 foreach ($mode in @('conhost','mintty')) {
  Check ((Get-Content "$base\$mode.log") -match "PASS $mode") "$mode Bash suite"
  Log (Get-Content "$base\$mode.log")
 }
 Check ((Get-Content "$base\nu-version.txt") -match 'Voyager7') 'Nushell version'
 Check ((Get-Content "$base\nu-help.txt") -match 'Usage') 'Nushell help'
 Check ((Get-Content "$base\nu-pipe.txt") -match 'Voyager7') 'Nushell pipe'
 Check ((Get-Content "$base\nu.log") -match 'PASS Nushell') 'Nushell suite'
 Log (Get-Content "$base\nu-resolution.txt")
 Log (Get-Content "$base\nu-which.txt")
 $completed = $true
} finally {
 foreach ($folder in @('git','nu','installed')) { if (Test-Path "$base\$folder") { Remove-Item -Recurse -Force "$base\$folder" } }
 if ($completed) { foreach ($archive in @('git.7z.exe','nu.zip')) { if (Test-Path "$base\$archive") { Remove-Item -Force "$base\$archive" } } }
}
