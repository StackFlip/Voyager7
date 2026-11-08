from PIL import Image, ImageDraw, ImageFont
F=ImageFont.truetype('/home/sal/.fonts/Windows_Fonts/segoeui.ttf',18)
B=ImageFont.truetype('/home/sal/.fonts/Windows_Fonts/seguisb.ttf',24)
V='build/w58/vm/'
def crop(path,box,z=1):
    im=Image.open(path).convert('RGB').crop(box)
    return im.resize((im.width*z,im.height*z),Image.NEAREST) if z!=1 else im
def row(title,items,maxw=2200):
    h=max(i.height for _,i in items)+34
    w=sum(i.width+16 for _,i in items)+16
    im=Image.new('RGB',(w,h+40),(255,255,255)); d=ImageDraw.Draw(im)
    d.text((16,4),title,fill=(20,20,20),font=B)
    x=16
    for label,i in items:
        im.paste(i,(x,40)); d.text((x,40+i.height+4),label,fill=(90,90,90),font=F); x+=i.width+16
    if im.width>maxw:
        s=maxw/im.width; im=im.resize((maxw,int(im.height*s)),Image.LANCZOS)
    return im
rows=[]
icons=Image.open('build/w58/icon-sheet.png').convert('RGB')
rows.append(row('Icons drawn in code (xtask/src/icon.rs): app, setup (install badge), uninstall (remove badge)',[('16-256 px on white/dark/blue; 16/20/24 zoomed, pixel-hinted',icons.resize((icons.width*2//3,icons.height*2//3),Image.LANCZOS))]))
for dom,name in [('win7','Windows 7 (Basic, QXL)'),('win10','Windows 10 22H2')]:
    p=V+dom+'/'
    tb=(0,860,330,900)
    items=[('terminal caption',crop(p+'win-terminal.png',(60,40,330,64),2)),
           ('taskbar',crop(p+'win-terminal.png',tb,1)),
           ('Settings caption',crop(p+'win-settings.png',(140,90,360,114),2)),
           ('Inspector caption',crop(p+'win-inspector.png',(140,90,360,114),2)),
           ('About caption',crop(p+'win-about.png',(140,90,360,114),2))]
    rows.append(row(name+': window icons (title bar, taskbar)',items))
    items=[('Alt+Tab',crop(p+'win-alttab.png',(610,370,990,480) if dom=='win7' else (500,150,1100,520),1)),
           ('setup, All users: shield on Install',crop(p+'setup-allusers.png',(60,40,560,470) if dom=='win7' else (60,40,560,480),1)),
           ('Finish (all users): no shield',crop(p+'setup-allusers-finish.png',(60,40,560,470) if dom=='win7' else (60,40,560,480),1)),
           ('uninstaller window',crop(p+'uninstall-window.png',(60,40,560,330),1))]
    rows.append(row(name+': Alt+Tab, setup and uninstaller',items))
    items=[('install folder',crop(p+'files-app.png',(40,40,800,460),1)),('Voyager7-Setup.exe',crop(p+'files-setup.png',(40,40,800,460),1)),('Start Menu folder',crop(p+'files-startmenu.png',(40,40,800,460),1))]
    rows.append(row(name+': file icons in Explorer (Ctrl+wheel view)',items))
w10=V+'win10/'
items=[('stale path, after upgrade',crop(w10+'startmenu-3-upgraded.png',(45,380,420,520),2)),('same path, fresh reinstall',crop(w10+'startmenu-5-fresh.png',(45,380,420,520),2)),('after ie4uinit -show',crop(w10+'startmenu-10-after-ie4uinit.png',(45,380,420,520),2)),('new install path',crop(w10+'startmenu-7-newpath.png',(45,380,420,520),2))]
rows.append(row('Windows 10 Start search: "Voyager7-Acceptance" (open finding: cached generic icon per exe path)',items))
pal=Image.open('build/w58/palette/palette-overview.png').convert('RGB')
rows.append(row('Command Palette rounding mockups (current, B r=6/8/12 layered AA, A r=8 SetWindowRgn)',[('details: build/w58/palette/',pal)]))
W=max(r.width for r in rows); H=sum(r.height+12 for r in rows)
out=Image.new('RGB',(W,H),(236,236,236)); y=0
for r in rows: out.paste(r,(0,y)); y+=r.height+12
out.save('build/w58/overview.png'); print(out.size)
