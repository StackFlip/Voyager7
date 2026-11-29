// QEMU guest agent SYSTEM/session 0 only. No interactive token or desktop access.
var sh = new ActiveXObject('WScript.Shell'), fs = new ActiveXObject('Scripting.FileSystemObject');
var root = 'C:\\v7\\scope-check', key = 'Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Voyager7-Acceptance';
var machineEnv = 'HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment';
var userEnv = 'HKCU\\Environment';
var common = sh.ExpandEnvironmentStrings('%ProgramData%') + '\\Microsoft\\Windows\\Start Menu\\Programs\\Voyager7-Acceptance';
var peruser = root + '\\roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Voyager7-Acceptance';
var flatMenu = parseInt(sh.RegRead('HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\CurrentBuildNumber'),10) >= 9200;
var userDest = root + '\\user', allDest = sh.ExpandEnvironmentStrings('%ProgramW6432%') + '\\Voyager7-Acceptance';
function assert(b, s) { if (!b) throw new Error(s); }
function rc(cmd) { return sh.Run(cmd, 0, true); }
function run(cmd) {
    WScript.Echo('RUN ' + cmd);
    var code = rc(cmd);
    // Back-to-back scratch upgrades can briefly meet an image-file sharing
    // lock. Bound retries to this specific error; all other failures are final.
    for (var retry = 0; code === 32 && retry < 5 && cmd.indexOf('setup.exe /S ') >= 0; retry++) {
        WScript.Echo('Transient sharing violation; retry ' + (retry + 1));
        WScript.Sleep(500);
        code = rc(cmd);
    }
    assert(code === 0, cmd + ': exit ' + code);
}
// "Open in Voyager7-Acceptance" verbs (ADR 0018): every class's command runs dest's exe.
var verbClasses = ['Directory','Directory\\Background','Drive','LibraryFolder\\background'];
function verbCommand(scope, cls) { try { return sh.RegRead(scope+'\\Software\\Classes\\'+cls+'\\shell\\Voyager7-Acceptance\\command\\'); } catch(e) { return null; } }
function verbs(scope, dest) {
    for (var i=0; i<verbClasses.length; i++) {
        var want = '"'+dest+'\\voyager7.exe" --class=voyager7-acceptance "--working-directory=%V\\."';
        assert(verbCommand(scope, verbClasses[i]) === want, scope+' '+verbClasses[i]+' context menu command: '+verbCommand(scope, verbClasses[i]));
    }
}
function noVerbs(scope) { for (var i=0; i<verbClasses.length; i++) assert(verbCommand(scope, verbClasses[i]) === null, scope+' '+verbClasses[i]+' context menu key remains'); }
function exists(k) { try { sh.RegRead(k + '\\InstallLocation'); return true; } catch(e) { return false; } }
function pathType(key) { var p = sh.Exec('reg.exe query '+quote(key)+' /v Path'); var out = p.StdOut.ReadAll(); assert(out.indexOf('REG_EXPAND_SZ')>=0, 'PATH registry type'); WScript.Echo(out); }
function registration(scope) { return sh.Exec('reg.exe query '+quote(scope+'\\'+key)).StdOut.ReadAll(); }
function stringTypes(scope) {
    var out = registration(scope);
    var names = ['DisplayName','DisplayVersion','Publisher','InstallLocation','DisplayIcon','UninstallString','QuietUninstallString','Choices'];
    for (var i=0; i<names.length; i++) assert(new RegExp('\\s'+names[i]+'\\s+REG_SZ\\s').test(out), names[i]+' must be REG_SZ');
    WScript.Echo(out);
}
function inventory(dest) {
    var result = '';
    var files = new Enumerator(fs.GetFolder(dest).Files);
    for (; !files.atEnd(); files.moveNext()) result += files.item().Name+':'+files.item().Size+';';
    var folders = new Enumerator(fs.GetFolder(dest).SubFolders);
    for (; !folders.atEnd(); folders.moveNext()) result += folders.item().Name+'{'+inventory(folders.item().Path)+'}';
    return result;
}
function copiedUninstall(scope, dest, menu, env) {
    var copy = root+'\\copied';
    assert(!fs.FolderExists(copy), 'copy scratch exists');
    fs.CopyFolder(dest,copy);
    var before = inventory(dest), reg = registration(scope), path = sh.RegRead(env+'\\Path');
    // Explicit scope also covers a copied machine image whose location cannot infer scope.
    run(quote(copy+'\\uninstall.exe')+' /S /'+(scope==='HKLM'?'ALLUSERS':'CURRENTUSER')+' '+quote('/D='+dest));
    WScript.Sleep(1500);
    assert(!fs.FolderExists(copy), 'copied uninstaller did not remove own folder');
    assert(inventory(dest)===before && registration(scope)===reg && sh.RegRead(env+'\\Path')===path, 'registered install changed by copied uninstall');
    links(menu,dest);
    WScript.Echo('COPIED UNINSTALL PASS '+scope+': own folder removed, /D ignored; registered files, metadata, PATH and shortcuts intact.');
}
function quote(s) { return '"' + s + '"'; }
function links(folder, dest) {
    if (flatMenu) {
        var flat = sh.CreateShortcut(folder + '.lnk');
        assert(fs.FileExists(folder + '.lnk') && flat.TargetPath.toLowerCase() === (dest + '\\voyager7.exe').toLowerCase() && flat.Arguments === '', 'flat launcher');
        assert(!fs.FolderExists(folder), 'legacy folder remains');
    } else {
        assert(!fs.FileExists(folder + '.lnk'), 'flat legacy link remains');
        var names = ['Voyager7', 'Uninstall Voyager7'], targets = ['voyager7.exe', 'uninstall.exe'];
        for (var i=0; i<2; i++) {
            var link = sh.CreateShortcut(folder + '\\' + names[i] + '.lnk');
            assert(fs.FileExists(folder + '\\' + names[i] + '.lnk') && link.TargetPath.toLowerCase() === (dest + '\\' + targets[i]).toLowerCase() && link.Arguments === '', 'link ' + names[i]);
        }
    }
}
function seedLayouts(folder, dest) {
    if (!fs.FolderExists(folder)) fs.CreateFolder(folder);
    var paths = [folder + '.lnk', folder + '\\Voyager7.lnk', folder + '\\Uninstall Voyager7.lnk'];
    for (var i=0; i<paths.length; i++) {
        var link = sh.CreateShortcut(paths[i]);
        link.TargetPath = dest + (i===2 ? '\\uninstall.exe' : '\\voyager7.exe'); link.Save();
    }
}
function noLinks(folder) { return !fs.FolderExists(folder) && !fs.FileExists(folder+'.lnk'); }
function install(scope, dest, flags) { return root + '\\setup.exe /S /' + scope + ' ' + quote('/D=' + dest) + ' ' + flags; }
// Refuse to overwrite any pre-existing scratch resources.
assert(!exists('HKCU\\'+key) && !exists('HKLM\\'+key), 'scratch registration already exists');
assert(!fs.FileExists(common+'.lnk') && !fs.FileExists(peruser+'.lnk') && !fs.FolderExists(common) && !fs.FolderExists(allDest) && !fs.FolderExists(userDest), 'scratch folders already exist');
var identity = sh.Exec('whoami /user').StdOut.ReadAll();
assert(identity.indexOf('S-1-5-18') >= 0, 'requires guest-agent SYSTEM token');
WScript.Echo(identity);
// Acceptance-only WM_PRINT renders the dialog and controls before ShowWindow;
// no screen pixels are read and no window reaches the interactive desktop.
for (var v = 0; v < 3; v++) {
    var view = ['welcome', 'progress', 'done'][v];
    var capture = root + '\\dialog-' + view + '.bmp';
    if (fs.FileExists(capture)) fs.DeleteFile(capture);
    sh.Environment('PROCESS')('VOYAGER7_SETUP_VIEW') = view;
    sh.Environment('PROCESS')('VOYAGER7_SETUP_CAPTURE') = capture;
    run(quote(root + '\\setup.exe'));
    assert(fs.FileExists(capture) && fs.GetFile(capture).Size > 54, 'WM_PRINT ' + view);
}
sh.Environment('PROCESS').Remove('VOYAGER7_SETUP_VIEW');
sh.Environment('PROCESS').Remove('VOYAGER7_SETUP_CAPTURE');
var oldSystem = sh.RegRead(machineEnv+'\\Path');
var oldUser = '', hadUser = false;
try { oldUser = sh.RegRead(userEnv+'\\Path'); hadUser = true; } catch(e) {}
run('reg.exe export '+quote(machineEnv)+' '+root+'\\machine-env.reg /y');
var hadEnv = rc('reg.exe export '+quote(userEnv)+' '+root+'\\user-env.reg /y') === 0;
sh.Environment('PROCESS')('APPDATA') = root+'\\roaming';
// Deliberately stale inherited PATH: registry writes cannot change this parent.
var inherited = sh.Environment('PROCESS')('PATH');
try {
    var cmd = install('CURRENTUSER', userDest, '');
    run(cmd); links(peruser, userDest); verbs('HKCU', userDest);
    assert(fs.FileExists(userDest+'\\fonts\\SymbolsNerdFont-Regular.ttf'), 'Nerd Font not installed by default');
    assert(fs.FileExists(userDest+'\\fonts\\anakron-8x12.v7bf.z') && fs.FileExists(userDest+'\\fonts\\ANAKRON-OFL.txt'), 'ANAKRON not installed by default');
    assert(!fs.FileExists(userDest+'\\ANAKRON-OFL.txt'), 'ANAKRON notice outside fonts');
    pathType(userEnv); stringTypes('HKCU');
    copiedUninstall('HKCU',userDest,peruser,userEnv);
    // Legacy expandable strings must load and be rewritten by upgrade.
    sh.RegWrite('HKCU\\'+key+'\\InstallLocation', userDest+'\\', 'REG_EXPAND_SZ');
    sh.RegWrite('HKCU\\'+key+'\\Choices', '11111', 'REG_EXPAND_SZ');
    // A build that embedded ANAKRON left its notice in the install root.
    var retired = fs.CreateTextFile(userDest+'\\ANAKRON-OFL.txt',true); retired.WriteLine('old'); retired.Close();
    // A build before Symbols Nerd Font shipped Cascadia Mono NF as the Nerd Font component.
    var oldNerd = ['CascadiaMonoNF.ttf','CascadiaMonoNF-LICENSE.txt'];
    for (var n = 0; n < oldNerd.length; n++) { var f = fs.CreateTextFile(userDest+'\\fonts\\'+oldNerd[n],true); f.WriteLine('old'); f.Close(); }
    run(root+'\\setup.exe /S /CURRENTUSER'); stringTypes('HKCU');
    assert(!fs.FileExists(userDest+'\\ANAKRON-OFL.txt'), 'upgrade removes the retired root ANAKRON notice');
    assert(!fs.FileExists(userDest+'\\fonts\\CascadiaMonoNF.ttf') && !fs.FileExists(userDest+'\\fonts\\CascadiaMonoNF-LICENSE.txt'), 'upgrade removes the retired Cascadia Mono NF files');
    var upgraded = sh.RegRead('HKCU\\'+key+'\\Choices');
    assert(upgraded.length === 8 && upgraded.substr(5) === '111', 'five-choice upgrade adds both optional fonts and the context menu');
    verbs('HKCU', userDest);
    assert(fs.FileExists(userDest+'\\fonts\\CascadiaMono.ttf') && fs.FileExists(userDest+'\\fonts\\NotoColorEmoji.ttf'), 'full font files');
    assert(exists('HKCU\\'+key), 'HKCU missing');
    assert(sh.RegRead(userEnv+'\\Path').toLowerCase().indexOf(userDest.toLowerCase())>=0, 'user PATH missing');
    assert(sh.Environment('PROCESS')('PATH') === inherited, 'unexpected parent environment change');
    WScript.Echo('Registry user PATH contains install; pre-existing parent PATH stays unchanged (broadcast cannot refresh it).');
    run(root+'\\path-probe.exe '+quote(root+'\\user-path.txt'));
    var report = fs.OpenTextFile(root+'\\user-path.txt',1); WScript.Echo(report.ReadAll()); report.Close();
    assert(rc(install('ALLUSERS',allDest,'')) === 1638, 'cross-scope machine install not refused');
    fs.CopyFile(userDest+'\\uninstall.exe',root+'\\uninstall-copy.exe',true);
    seedLayouts(peruser,userDest);
    run(cmd); links(peruser,userDest);
    run(cmd+' /noshortcut'); assert(noLinks(peruser), 'user disabled shortcut cleanup');
    run(cmd+' /choices=11111'); links(peruser,userDest);
    // The context menu (checked by default): opt out removes the keys and is retained.
    run(cmd+' /nocontextmenu'); noVerbs('HKCU');
    assert(sh.RegRead('HKCU\\'+key+'\\Choices').charAt(7) === '0', 'context menu opt-out saved');
    run(cmd); noVerbs('HKCU');
    run(cmd+' /choices=11111111'); verbs('HKCU', userDest);
    // The Nerd Font (checked by default): opt out removes it and is retained, opt in restores it.
    run(cmd+' /nonerdfont');
    assert(!fs.FileExists(userDest+'\\fonts\\SymbolsNerdFont-Regular.ttf') && !fs.FileExists(userDest+'\\fonts\\SymbolsNerdFont-LICENSE.txt'), 'Nerd Font opt-out removes the files');
    assert(sh.RegRead('HKCU\\'+key+'\\Choices').charAt(5) === '0', 'Nerd Font opt-out saved');
    run(cmd); assert(!fs.FileExists(userDest+'\\fonts\\SymbolsNerdFont-Regular.ttf'), 'Nerd Font opt-out retained');
    run(cmd+' /nerdfont');
    assert(fs.FileExists(userDest+'\\fonts\\SymbolsNerdFont-Regular.ttf') && fs.FileExists(userDest+'\\fonts\\SymbolsNerdFont-LICENSE.txt'), 'Nerd Font opt-in restores it');
    // The nostalgia font (checked by default): the same opt-out, retention and opt-in.
    run(cmd+' /noanakron');
    assert(!fs.FileExists(userDest+'\\fonts\\anakron-8x12.v7bf.z') && !fs.FileExists(userDest+'\\fonts\\ANAKRON-OFL.txt'), 'ANAKRON opt-out removes the files');
    assert(sh.RegRead('HKCU\\'+key+'\\Choices').charAt(6) === '0', 'ANAKRON opt-out saved');
    run(cmd); assert(!fs.FileExists(userDest+'\\fonts\\anakron-8x12.v7bf.z'), 'ANAKRON opt-out retained');
    run(cmd+' /anakron');
    assert(fs.FileExists(userDest+'\\fonts\\anakron-8x12.v7bf.z') && fs.FileExists(userDest+'\\fonts\\ANAKRON-OFL.txt'), 'ANAKRON opt-in restores it');
    seedLayouts(peruser,userDest);
    sh.RegWrite('HKCU\\'+key+'\\InstallLocation',userDest.toUpperCase()+'\\','REG_SZ');
    run(quote(userDest+'\\uninstall.exe')+' /S '+quote('/D='+root+'\\ignored'));
    WScript.Sleep(1500);
    assert(!exists('HKCU\\'+key) && noLinks(peruser) && !fs.FileExists(userDest+'\\uninstall.exe') && !fs.FileExists(userDest+'\\fonts\\SymbolsNerdFont-Regular.ttf') && !fs.FileExists(userDest+'\\fonts\\anakron-8x12.v7bf.z'), 'user uninstall leftovers');
    noVerbs('HKCU');
    cmd = install('ALLUSERS', allDest, '');
    run(cmd); links(common, allDest); verbs('HKLM', allDest);
    pathType(machineEnv); stringTypes('HKLM');
    copiedUninstall('HKLM',allDest,common,machineEnv);
    sh.RegWrite('HKLM\\'+key+'\\Choices', '11111', 'REG_EXPAND_SZ');
    run(root+'\\setup.exe /S /ALLUSERS'); stringTypes('HKLM');
    assert(sh.RegRead('HKLM\\'+key+'\\InstallLocation') === allDest, 'HKLM destination');
    assert(sh.RegRead(machineEnv+'\\Path').toLowerCase().indexOf(allDest.toLowerCase())>=0, 'system PATH missing');
    run(root+'\\path-probe.exe '+quote(root+'\\machine-path.txt'));
    report = fs.OpenTextFile(root+'\\machine-path.txt',1); WScript.Echo(report.ReadAll()); report.Close();
    assert(rc(install('CURRENTUSER',userDest,'')) === 1638, 'cross-scope user install not refused');
    // Same-scope upgrade and retained choices; settings are kept.
    var foreign = fs.CreateTextFile(allDest+'\\foreign.txt',true); foreign.WriteLine('preserve'); foreign.Close();
    seedLayouts(common,allDest);
    run(cmd+' /nofonts /noemoji /noconpty'); links(common,allDest);
    run(cmd);
    assert(sh.RegRead('HKLM\\'+key+'\\Choices') === '00110111', 'retained choices');
    verbs('HKLM', allDest);
    run(cmd+' /noshortcut /nopath');
    assert(noLinks(common), 'disabled common shortcut remains');
    assert(sh.RegRead(machineEnv+'\\Path').toLowerCase().indexOf(allDest.toLowerCase())<0, 'disabled system PATH remains');
    // Reenable using the exact-choice handoff used by elevated relaunch.
    run(cmd+' /choices=11111'); links(common,allDest);
    assert(fs.FileExists(allDest+'\\conpty.dll') === (parseInt(sh.RegRead('HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\CurrentBuildNumber'),10) >= 17763), 'OS-dependent ConPTY files');
    seedLayouts(common,allDest);
    run(root+'\\path-probe.exe /cleanup-parent '+quote(allDest));
    WScript.Echo('Original-parent cleanup wait passed.');
    WScript.Sleep(1500);
    assert(!exists('HKLM\\'+key) && noLinks(common) && !fs.FileExists(allDest+'\\uninstall.exe'), 'machine uninstall leftovers');
    noVerbs('HKLM');
    assert(sh.RegRead(machineEnv+'\\Path').toLowerCase().indexOf(allDest.toLowerCase())<0, 'uninstall system PATH remains');
    assert(fs.FileExists(allDest+'\\foreign.txt'), 'foreign file removed');
    fs.DeleteFile(allDest+'\\foreign.txt'); fs.DeleteFolder(allDest);
    WScript.Echo('ALL HEADLESS PACKAGE CHECKS PASSED: both scopes, cross-scope refusal, full install, upgrade, retained choices, shortcuts, PATH, context menu, uninstall, foreign-file preservation.');
} finally {
    // Best-effort scratch uninstall before restoring exactly the saved environment.
    if (fs.FileExists(userDest+'\\uninstall.exe')) rc(quote(userDest+'\\uninstall.exe')+' /S');
    if (fs.FileExists(allDest+'\\uninstall.exe')) rc(quote(allDest+'\\uninstall.exe')+' /S');
    rc('reg.exe delete HKCU\\'+key+' /f'); rc('reg.exe delete HKLM\\'+key+' /f');
    for (var v=0; v<verbClasses.length; v++) for (var h=0; h<2; h++) rc('reg.exe delete '+quote(['HKCU','HKLM'][h]+'\\Software\\Classes\\'+verbClasses[v]+'\\shell\\Voyager7-Acceptance')+' /f');
    WScript.Sleep(1500);
    if (fs.FileExists(allDest+'\\foreign.txt')) fs.DeleteFile(allDest+'\\foreign.txt');
    if (fs.FolderExists(allDest)) fs.DeleteFolder(allDest);
    run('reg.exe import '+root+'\\machine-env.reg');
    if (hadEnv) run('reg.exe import '+root+'\\user-env.reg');
    if (!hadUser) rc('reg.exe delete '+quote(userEnv)+' /v Path /f');
    assert(sh.RegRead(machineEnv+'\\Path') === oldSystem, 'system PATH restoration');
    if (hadUser) assert(sh.RegRead(userEnv+'\\Path') === oldUser, 'user PATH restoration');
    assert(!exists('HKCU\\'+key) && !exists('HKLM\\'+key) && noLinks(common) && noLinks(peruser), 'scratch registration/links cleanup');
    WScript.Echo('RESTORE AUDIT PASSED: original system/user PATH, no scratch registration or links.');
}
