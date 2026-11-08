$base='C:\v7\w61'
$report="$base\acceptance.txt"
$ErrorActionPreference='Stop'
try {
 $ours=@(Get-Process | Where-Object {try {$_.Path -like "$base\*"}catch{$false}})
 $pinDir="$env:APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"
 $links=@();if(Test-Path $pinDir){foreach($f in Get-ChildItem "$pinDir\*.lnk"){$l=(New-Object -ComObject WScript.Shell).CreateShortcut($f.FullName);if($l.TargetPath -like "$base\*"){$links+=$f.FullName}}}
 Set-Content $report "Own processes: $($ours.Count); own pins: $($links.Count)"
 Add-Content $report ($ours | Out-String);Add-Content $report ($links | Out-String)
 if($ours.Count -eq 0 -and $links.Count -eq 0){Add-Content $report 'RESULT PASS'}else{Add-Content $report 'RESULT FAIL'}
} catch {Set-Content $report "RESULT FAIL $_"}
