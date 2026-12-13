' Starts ChipCAM's Send-from-SolidCraft watcher at sign-in: no window, no browser, about 5 MB of memory.
' Remove this file from the Startup folder (Win+R, shell:startup) to turn it off.
Set sh = CreateObject("WScript.Shell")
app = sh.ExpandEnvironmentStrings("%LOCALAPPDATA%\ChipCAM")
cli = sh.ExpandEnvironmentStrings("%ProgramFiles%\SolidCraft\solidcraft-cli.exe")
Set fso = CreateObject("Scripting.FileSystemObject")
If fso.FileExists(cli) Then sh.Environment("Process")("SOLIDCRAFT_CLI") = cli
sh.Run """" & app & "\chipcam.exe"" --watch --no-open", 0, False
