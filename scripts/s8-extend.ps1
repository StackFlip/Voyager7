$s=New-Object -ComObject Schedule.Service
$s.Connect()
$f=$s.GetFolder('\')
$t=$f.GetTask('Voyager7S8')
$d=$t.Definition
$d.Settings.ExecutionTimeLimit='PT2H'
$f.RegisterTaskDefinition('Voyager7S8',$d,6,'Sal',$null,3)|Out-Null
