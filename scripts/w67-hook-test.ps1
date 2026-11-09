$ErrorActionPreference='Stop'
function global:prompt { 'USER-PROMPT-KEPT> ' }
$hook=[IO.File]::ReadAllText('C:\v7\w67\hook.ps1').Replace('__TITLE__','$false')
. ([scriptblock]::Create($hook))
$old=[Console]::Out
$writer=New-Object IO.StringWriter
[Console]::SetOut($writer)
try { $visible=prompt } finally { [Console]::SetOut($old) }
$raw=$writer.ToString()
[IO.File]::WriteAllText('C:\v7\w67\emitted.txt',($raw.Replace([string][char]27,'<ESC>').Replace([string][char]7,'<BEL>')))
if($visible -ne 'USER-PROMPT-KEPT> '){throw "prompt changed: $visible"}
if($raw -notlike '*]7;file://*/*'){throw "cwd missing: $raw"}
'PASS user prompt preserved; emitted cwd captured'
