// Run via guest agent as SYSTEM in session 0. Never use Sal's desktop token.
var shell = new ActiveXObject('WScript.Shell');
var fs = new ActiveXObject('Scripting.FileSystemObject');
var root = 'C:\\v7\\start-menu-check', dest = root + '\\install';
var key = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Voyager7';
var backup = 'C:\\v7\\start-menu-key.reg', had = false;
try { shell.RegRead(key + '\\InstallLocation'); had = true; } catch (e) {}
function run(command) {
    var rc = shell.Run(command, 0, true);
    if (rc !== 0) throw new Error(command + ': exit ' + rc);
}
if (had) run('reg.exe export ' + key + ' ' + backup + ' /y');
shell.Environment('PROCESS')('APPDATA') = root + '\\roaming';
var programs = root + '\\roaming\\Microsoft\\Windows\\Start Menu\\Programs';
var folder = programs + '\\Voyager7', flat = programs + '\\Voyager7.lnk';
function links() {
    var names = ['Voyager7', 'Uninstall Voyager7'];
    var targets = ['voyager7.exe', 'uninstall.exe'];
    for (var i = 0; i < names.length; i++) {
        var path = folder + '\\' + names[i] + '.lnk';
        if (!fs.FileExists(path)) throw new Error('missing ' + path);
        var link = shell.CreateShortcut(path);
        if (link.TargetPath.toLowerCase() !== (dest + '\\' + targets[i]).toLowerCase() || link.Arguments !== '') throw new Error('wrong link ' + path);
        WScript.Echo(path + ' -> ' + link.TargetPath + ' args=empty');
    }
    if (fs.FileExists(flat)) throw new Error('legacy shortcut remains');
}
var setup = 'C:\\v7\\start-menu-setup.exe /S /D=' + dest + ' /nopath';
try {
    if (had) run('reg.exe delete ' + key + ' /f');
    run(setup + ' /nofonts /noemoji /noconpty'); links();
    fs.CopyFile(folder + '\\Voyager7.lnk', flat, true);
    run(setup); links();
    run(setup + ' /noshortcut');
    if (fs.FolderExists(folder) || fs.FileExists(flat)) throw new Error('noshortcut left links');
    shell.RegWrite(key + '\\Choices', '11100', 'REG_SZ');
    run(setup); links();
    run(dest + '\\uninstall.exe /S /D=' + dest);
    if (fs.FolderExists(folder) || fs.FileExists(flat)) throw new Error('uninstall left folder');
    var exists = false;
    try { shell.RegRead(key + '\\InstallLocation'); exists = true; } catch (e) {}
    if (exists) throw new Error('uninstall key remains');
    WScript.Echo('PASS install / upgrade migration / noshortcut / uninstall');
} finally {
    shell.Run('reg.exe delete ' + key + ' /f', 0, true);
    if (had) { run('reg.exe import ' + backup); fs.DeleteFile(backup); }
}
