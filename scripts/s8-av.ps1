$ErrorActionPreference='Continue'
"TIME $(Get-Date -Format o)" 
Get-WmiObject -Namespace root\SecurityCenter2 -Class AntiVirusProduct | Format-List *
Get-Service WinDefend,MsMpSvc | Format-List *
if (Get-Command Get-MpComputerStatus -ErrorAction SilentlyContinue) {Get-MpComputerStatus | Format-List *;Get-MpThreatDetection | Format-List *}
Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-Windows Defender/Operational';StartTime=(Get-Date).AddHours(-2)} -ErrorAction SilentlyContinue | Select-Object TimeCreated,Id,Message | Format-List
$mp="$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
"MPCMD EXISTS $(Test-Path $mp)"
if(Test-Path $mp){& $mp -?}
