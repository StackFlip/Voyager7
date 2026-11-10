Set s = CreateObject("Schedule.Service")
s.Connect
Set f = s.GetFolder("\")
Set t = f.GetTask("Voyager7S8")
Set d = t.Definition
d.Settings.ExecutionTimeLimit = "PT2H"
f.RegisterTaskDefinition "Voyager7S8", d, 6, "Sal", Empty, 3
WScript.Echo "Extended S8 task to " & d.Settings.ExecutionTimeLimit
