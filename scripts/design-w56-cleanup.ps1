Get-Process | Where-Object { $_.Path -like 'C:\v7\design-w56\*' } | Stop-Process -Force
