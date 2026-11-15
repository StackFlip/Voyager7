:; _v7_demo=$(<"$0"); _v7_demo=${_v7_demo#*$'\n'}; exec "$BASH" -c "${_v7_demo//$'\r'/}" "$0" "$@" #
: <<'__VOYAGER7_BATCH__'
@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem UTF-8 without BOM; CRLF required for native Win7 cmd. Literal ESC below.
rem Usage: unicode-demo.bat [--no-pause] (or bash path/to/unicode-demo.bat)
for /f "tokens=2 delims=:" %%C in ('chcp') do set "RENDERING_CODEPAGE=%%C"
chcp 65001 >nul
set "RENDERING_ESC="
<nul set /p "=%RENDERING_ESC%[2J%RENDERING_ESC%[H"
echo(
echo(=== Original samples ^(all prior cases retained^) ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(Box drawing: every solid border should connect.
echo(┌──────────────────────────────┐
echo(│ Light                        │
echo(├──────────────┬───────────────┤
echo(│              │               │
echo(└──────────────┴───────────────┘
echo(┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
echo(┃ Heavy                        ┃
echo(┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
echo(╔══════════════════════════════╗
echo(║ Double                       ║
echo(╚══════════════════════════════╝
echo(
echo(Emoji ^(each group should align with the closing ^| below^):
echo(^|😀😁😂🤣😊😉😍🫣🤯🥳^|
echo(^|👍👎🙌🤝✌️🤟🤲🙏👋🤌^|
echo(^|🐶🐱🐭🐹🐰🦊🐻🐼🐨🦁^|
echo(^|🌸🌻🌲🌴🌵🌊🌞🌧️🌈❄️^|
echo(^|🍎🍌🍕🍔🍣🍩🍪☕🍷🍺^|
echo(^|🚗🚲✈️🚀⌚💡📱💻🔑🧭^|
echo(^|12345678901234567890^|
echo(❤️💔⭐⚡🔥❗✅🔒🎯🎵
echo(
echo(Presentation selectors:
echo(Bare lightning ^(configured font^): ⚡
echo(Explicit text:  ⚡︎ ❤︎ ✈︎
echo(Explicit emoji: ⚡️ ❤️ ✈️
echo(Mixed: ❤︎❤️❤︎❤️
echo(
echo([1mBold emoji: 😀👍🐱❤️✈️[0m
echo([42m[30m Powerline arrows [49m[32m[0m
echo([32m[42m[30m Same font glyphs [0m
echo([31m┌──── red border ────┐[0m
echo([31m│                    │[0m
echo([31m└────────────────────┘[0m
echo(
echo(=== Arabic, Persian, Urdu and Hebrew ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(Logical Unicode text: compare joining, mark placement and BiDi policy.
echo(Isolated letters: ا ب ت ث ج ح خ د ر س ش ص ض ط ظ ع غ ف ق ك ل م ن ه و ي
echo(Joined words: العربية مرحبا بالعالم ببب تتت سسس ممم
echo(Lam-alef: لا لأ لإ لآ   presentation forms: ﻻ ﻷ ﻹ ﻵ
echo(Harakat: اَلْعَرَبِيَّةُ مُحَمَّدٌ بِسْمِ اللَّهِ
echo(Arabic digits: ٠١٢٣٤٥٦٧٨٩   Persian digits: ۰۱۲۳۴۵۶۷۸۹
echo(Persian: پ چ ژ گ ک ی فارسی   Urdu: ٹ ڈ ڑ ں ھ ہ ے اردو
echo(Hebrew: שלום עולם שָׁלוֹם עוֹלָם  אבגדהוזחטיכלמנסעפצקרשת
echo(LTR [العربية 123, 45.67!] / file.txt ^(שלום 2026^) END
echo(العربية: Voyager7 ^(v1.2^), 123 + ٤٥٦ = ? البريد user@example.com
echo(Explicit RLI isolate: [⁧العربية 123 ^(أ^)⁩] / LTR end
echo(Correct: joining/marks stay with their bases; BiDi ordering varies by terminal.
echo(
echo(=== World scripts and CJK cell alignment ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(Columns: each CJK/Hangul row has ten wide glyphs ^(20 cells^).
echo(^|12345678901234567890^|
echo(^|中文日本語漢字天地人^|
echo(^|가나다라마바사아자차^|
echo(Hangul composition: 한글 / 한글
echo(Devanagari: हिन्दी क्ष त्र ज्ञ कि की कु कू के कै को कौ
echo(Thai: ภาษาไทย กิ กี กึ กื กุ กู ก่ ก้ ก๊ ก๋ น้ำ
echo(Tamil: தமிழ் கி கீ கு கூ கெ கே கை கொ கோ கௌ
echo(Greek: ΑΒΓΔΕΖΗΘ αβγδεζηθ άέήίόύώ ΐ ΰ
echo(Cyrillic: АБВГДЕЁЖЗИЙКЛМНОП абвгдеёжзийклмноп Україна
echo(Correct: marks attach without phantom cells; wide right bars meet the ruler.
echo(
echo(=== Latin-1 and Latin Extended A-G / Additional ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(U+0080-009F are C1 controls, deliberately not emitted.
echo(NBSP U+00A0 and soft hyphen U+00AD may be invisible.
echo(U+00A0   ¡¢£¤¥¦§¨©ª«¬­®¯
echo(U+00B0  °±²³´µ¶·¸¹º»¼½¾¿
echo(U+00C0  ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏ
echo(U+00D0  ÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞß
echo(U+00E0  àáâãäåæçèéêëìíîï
echo(U+00F0  ðñòóôõö÷øùúûüýþÿ
echo(U+0100  ĀāĂăĄąĆćĈĉĊċČčĎď
echo(U+0110  ĐđĒēĔĕĖėĘęĚěĜĝĞğ
echo(U+0120  ĠġĢģĤĥĦħĨĩĪīĬĭĮį
echo(U+0130  İıĲĳĴĵĶķĸĹĺĻļĽľĿ
echo(U+0140  ŀŁłŃńŅņŇňŉŊŋŌōŎŏ
echo(U+0150  ŐőŒœŔŕŖŗŘřŚśŜŝŞş
echo(U+0160  ŠšŢţŤťŦŧŨũŪūŬŭŮů
echo(U+0170  ŰűŲųŴŵŶŷŸŹźŻżŽžſ
echo(U+0180  ƀƁƂƃƄƅƆƇƈƉƊƋƌƍƎƏ
echo(U+0190  ƐƑƒƓƔƕƖƗƘƙƚƛƜƝƞƟ
echo(U+01A0  ƠơƢƣƤƥƦƧƨƩƪƫƬƭƮƯ
echo(U+01B0  ưƱƲƳƴƵƶƷƸƹƺƻƼƽƾƿ
echo(U+01C0  ǀǁǂǃǄǅǆǇǈǉǊǋǌǍǎǏ
echo(U+01D0  ǐǑǒǓǔǕǖǗǘǙǚǛǜǝǞǟ
echo(U+01E0  ǠǡǢǣǤǥǦǧǨǩǪǫǬǭǮǯ
echo(U+01F0  ǰǱǲǳǴǵǶǷǸǹǺǻǼǽǾǿ
echo(U+0200  ȀȁȂȃȄȅȆȇȈȉȊȋȌȍȎȏ
echo(U+0210  ȐȑȒȓȔȕȖȗȘșȚțȜȝȞȟ
echo(U+0220  ȠȡȢȣȤȥȦȧȨȩȪȫȬȭȮȯ
echo(U+0230  ȰȱȲȳȴȵȶȷȸȹȺȻȼȽȾȿ
echo(U+0240  ɀɁɂɃɄɅɆɇɈɉɊɋɌɍɎɏ
echo(Latin Extended Additional
echo(U+1E00  ḀḁḂḃḄḅḆḇḈḉḊḋḌḍḎḏ
echo(U+1E10  ḐḑḒḓḔḕḖḗḘḙḚḛḜḝḞḟ
echo(U+1E20  ḠḡḢḣḤḥḦḧḨḩḪḫḬḭḮḯ
echo(U+1E30  ḰḱḲḳḴḵḶḷḸḹḺḻḼḽḾḿ
echo(U+1E40  ṀṁṂṃṄṅṆṇṈṉṊṋṌṍṎṏ
echo(U+1E50  ṐṑṒṓṔṕṖṗṘṙṚṛṜṝṞṟ
echo(U+1E60  ṠṡṢṣṤṥṦṧṨṩṪṫṬṭṮṯ
echo(U+1E70  ṰṱṲṳṴṵṶṷṸṹṺṻṼṽṾṿ
echo(U+1E80  ẀẁẂẃẄẅẆẇẈẉẊẋẌẍẎẏ
echo(U+1E90  ẐẑẒẓẔẕẖẗẘẙẚẛẜẝẞẟ
echo(U+1EA0  ẠạẢảẤấẦầẨẩẪẫẬậẮắ
echo(U+1EB0  ẰằẲẳẴẵẶặẸẹẺẻẼẽẾế
echo(U+1EC0  ỀềỂểỄễỆệỈỉỊịỌọỎỏ
echo(U+1ED0  ỐốỒồỔổỖỗỘộỚớỜờỞở
echo(U+1EE0  ỠỡỢợỤụỦủỨứỪừỬửỮữ
echo(U+1EF0  ỰựỲỳỴỵỶỷỸỹỺỻỼỽỾỿ
echo(Latin Extended C
echo(U+2C60  ⱠⱡⱢⱣⱤⱥⱦⱧⱨⱩⱪⱫⱬⱭⱮⱯ
echo(U+2C70  ⱰⱱⱲⱳⱴⱵⱶⱷⱸⱹⱺⱻⱼⱽⱾⱿ
echo(Latin Extended D
echo(U+A720  ꜠꜡ꜢꜣꜤꜥꜦꜧꜨꜩꜪꜫꜬꜭꜮꜯ
echo(U+A730  ꜰꜱꜲꜳꜴꜵꜶꜷꜸꜹꜺꜻꜼꜽꜾꜿ
echo(U+A740  ꝀꝁꝂꝃꝄꝅꝆꝇꝈꝉꝊꝋꝌꝍꝎꝏ
echo(U+A750  ꝐꝑꝒꝓꝔꝕꝖꝗꝘꝙꝚꝛꝜꝝꝞꝟ
echo(U+A760  ꝠꝡꝢꝣꝤꝥꝦꝧꝨꝩꝪꝫꝬꝭꝮꝯ
echo(U+A770  ꝰꝱꝲꝳꝴꝵꝶꝷꝸꝹꝺꝻꝼꝽꝾꝿ
echo(U+A780  ꞀꞁꞂꞃꞄꞅꞆꞇꞈ꞉꞊ꞋꞌꞍꞎꞏ
echo(U+A790  ꞐꞑꞒꞓꞔꞕꞖꞗꞘꞙꞚꞛꞜꞝꞞꞟ
echo(U+A7A0  ꞠꞡꞢꞣꞤꞥꞦꞧꞨꞩꞪꞫꞬꞭꞮꞯ
echo(U+A7B0  ꞰꞱꞲꞳꞴꞵꞶꞷꞸꞹꞺꞻꞼꞽꞾꞿ
echo(U+A7C0  ꟀꟁꟂꟃꟄꟅꟆꟇꟈꟉꟊꟋꟌꟍ꟎꟏
echo(U+A7D0  Ꟑꟑ꟒ꟓ꟔ꟕꟖꟗꟘꟙꟚꟛꟜ꟝꟞꟟
echo(U+A7E0  ꟠꟡꟢꟣꟤꟥꟦꟧꟨꟩꟪꟫꟬꟭꟮꟯
echo(U+A7F0  ꟰꟱ꟲꟳꟴꟵꟶꟷꟸꟹꟺꟻꟼꟽꟾꟿ
echo(Latin Extended E
echo(U+AB30  ꬰꬱꬲꬳꬴꬵꬶꬷꬸꬹꬺꬻꬼꬽꬾꬿ
echo(U+AB40  ꭀꭁꭂꭃꭄꭅꭆꭇꭈꭉꭊꭋꭌꭍꭎꭏ
echo(U+AB50  ꭐꭑꭒꭓꭔꭕꭖꭗꭘꭙꭚ꭛ꭜꭝꭞꭟ
echo(U+AB60  ꭠꭡꭢꭣꭤꭥꭦꭧꭨꭩ꭪꭫꭬꭭꭮꭯
echo(Latin Extended F
echo(U+10780  𐞀𐞁𐞂𐞃𐞄𐞅𐞆𐞇𐞈𐞉𐞊𐞋𐞌𐞍𐞎𐞏
echo(U+10790  𐞐𐞑𐞒𐞓𐞔𐞕𐞖𐞗𐞘𐞙𐞚𐞛𐞜𐞝𐞞𐞟
echo(U+107A0  𐞠𐞡𐞢𐞣𐞤𐞥𐞦𐞧𐞨𐞩𐞪𐞫𐞬𐞭𐞮𐞯
echo(U+107B0  𐞰𐞱𐞲𐞳𐞴𐞵𐞶𐞷𐞸𐞹𐞺𐞻𐞼𐞽𐞾𐞿
echo(Latin Extended G ^(unassigned slots may be blank/tofu^)
echo(U+1DF00  𝼀𝼁𝼂𝼃𝼄𝼅𝼆𝼇𝼈𝼉𝼊𝼋𝼌𝼍𝼎𝼏
echo(U+1DF10  𝼐𝼑𝼒𝼓𝼔𝼕𝼖𝼗𝼘𝼙𝼚𝼛𝼜𝼝𝼞𝼟
echo(U+1DF20  𝼠𝼡𝼢𝼣𝼤𝼥𝼦𝼧𝼨𝼩𝼪𝼫𝼬𝼭𝼮𝼯
echo(U+1DF30  𝼰𝼱𝼲𝼳𝼴𝼵𝼶𝼷𝼸𝼹𝼺𝼻𝼼𝼽𝼾𝼿
echo(U+1DF40  𝽀𝽁𝽂𝽃𝽄𝽅𝽆𝽇𝽈𝽉𝽊𝽋𝽌𝽍𝽎𝽏
echo(U+1DF50  𝽐𝽑𝽒𝽓𝽔𝽕𝽖𝽗𝽘𝽙𝽚𝽛𝽜𝽝𝽞𝽟
echo(U+1DF60  𝽠𝽡𝽢𝽣𝽤𝽥𝽦𝽧𝽨𝽩𝽪𝽫𝽬𝽭𝽮𝽯
echo(U+1DF70  𝽰𝽱𝽲𝽳𝽴𝽵𝽶𝽷𝽸𝽹𝽺𝽻𝽼𝽽𝽾𝽿
echo(U+1DF80  𝾀𝾁𝾂𝾃𝾄𝾅𝾆𝾇𝾈𝾉𝾊𝾋𝾌𝾍𝾎𝾏
echo(U+1DF90  𝾐𝾑𝾒𝾓𝾔𝾕𝾖𝾗𝾘𝾙𝾚𝾛𝾜𝾝𝾞𝾟
echo(U+1DFA0  𝾠𝾡𝾢𝾣𝾤𝾥𝾦𝾧𝾨𝾩𝾪𝾫𝾬𝾭𝾮𝾯
echo(U+1DFB0  𝾰𝾱𝾲𝾳𝾴𝾵𝾶𝾷𝾸𝾹𝾺𝾻𝾼𝾽𝾾𝾿
echo(U+1DFC0  𝿀𝿁𝿂𝿃𝿄𝿅𝿆𝿇𝿈𝿉𝿊𝿋𝿌𝿍𝿎𝿏
echo(U+1DFD0  𝿐𝿑𝿒𝿓𝿔𝿕𝿖𝿗𝿘𝿙𝿚𝿛𝿜𝿝𝿞𝿟
echo(U+1DFE0  𝿠𝿡𝿢𝿣𝿤𝿥𝿦𝿧𝿨𝿩𝿪𝿫𝿬𝿭𝿮𝿯
echo(U+1DFF0  𝿰𝿱𝿲𝿳𝿴𝿵𝿶𝿷𝿸𝿹𝿺𝿻𝿼𝿽𝿾𝿿
echo(
echo(=== Combining, zero-width and emoji clusters ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(Precomposed / decomposed: é / é   Å / Å   ñ / ñ   ö / ö
echo(Stacked: ạ́ ế o̸ x⃗ n̈́   leading mark on dotted circle: ◌́
echo(ZWNJ / ZWJ: می‌روم / می‍روم   Latin: A‌B A‍B
echo(ZWJ: 👩‍💻 👨‍👩‍👧‍👦 🏳️‍🌈 👩‍🚀 👨‍❤️‍👨
echo(Flags: 🇱🇧 🇺🇸 🇯🇵 🇺🇳   skin tones: 👍🏻 👍🏼 👍🏽 👍🏾 👍🏿 👩🏽‍💻
echo(Keycaps: 0️⃣ 1️⃣ 2️⃣ 9️⃣ #️⃣ *️⃣
echo(VS15 text: ☎︎ ☀︎ ♥︎ ⚙︎   VS16 emoji: ☎️ ☀️ ♥️ ⚙️
echo(^|éééééééééé^| ^<- ten cells, same bar column below
echo(^|1234567890^|
echo(Correct: no detached accents; supported ZWJ sequences form single clusters.
echo(Emoji width/presentation varies with fonts and terminal Unicode version.
echo(
echo(=== Complete box drawing U+2500-257F ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(U+2500  ─━│┃┄┅┆┇┈┉┊┋┌┍┎┏
echo(U+2510  ┐┑┒┓└┕┖┗┘┙┚┛├┝┞┟
echo(U+2520  ┠┡┢┣┤┥┦┧┨┩┪┫┬┭┮┯
echo(U+2530  ┰┱┲┳┴┵┶┷┸┹┺┻┼┽┾┿
echo(U+2540  ╀╁╂╃╄╅╆╇╈╉╊╋╌╍╎╏
echo(U+2550  ═║╒╓╔╕╖╗╘╙╚╛╜╝╞╟
echo(U+2560  ╠╡╢╣╤╥╦╧╨╩╪╫╬╭╮╯
echo(U+2570  ╰╱╲╳╴╵╶╷╸╹╺╻╼╽╾╿
echo(╭──────╮ ┏━━━━━━┓ ╔══════╗ ┌──╥──┐
echo(│round │ ┃heavy ┃ ║double║ │  ║  │
echo(╰──────╯ ┗━━━━━━┛ ╚══════╝ ╞══╬══╡
echo(┌┄┄┄┄┄┄┐ ┏┅┅┅┅┅┅┓        │  ║  │
echo(┆ dash ┆ ┇ dash ┇        └──╨──┘
echo(└┄┄┄┄┄┄┘ ┗┅┅┅┅┅┅┛
echo(Correct: solid joins touch, double lines stay parallel, dashes stay distinct.
echo(
echo(=== Blocks, shades, quadrants and geometric shapes ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(U+2580  ▀▁▂▃▄▅▆▇█▉▊▋▌▍▎▏
echo(U+2590  ▐░▒▓▔▕▖▗▘▙▚▛▜▝▞▟
echo(U+25A0  ■□▢▣▤▥▦▧▨▩▪▫▬▭▮▯
echo(U+25B0  ▰▱▲△▴▵▶▷▸▹►▻▼▽▾▿
echo(U+25C0  ◀◁◂◃◄◅◆◇◈◉◊○◌◍◎●
echo(U+25D0  ◐◑◒◓◔◕◖◗◘◙◚◛◜◝◞◟
echo(U+25E0  ◠◡◢◣◤◥◦◧◨◩◪◫◬◭◮◯
echo(U+25F0  ◰◱◲◳◴◵◶◷◸◹◺◻◼◽◾◿
echo(████████████████ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓ ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒ ░░░░░░░░░░░░░░░░
echo(▛▀▀▀▀▜ ▗▄▄▄▄▖ ▙▄▄▄▄▟ ▐▌▐▌▐▌
echo(Correct: full blocks tile without seams; shades have uniform density.
echo(
echo(=== Sextants and legacy computing ^(font support varies^) ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(All sextants U+1FB00-1FB3B; remaining legacy block follows.
echo(U+1FB00  🬀🬁🬂🬃🬄🬅🬆🬇🬈🬉🬊🬋🬌🬍🬎🬏
echo(U+1FB10  🬐🬑🬒🬓🬔🬕🬖🬗🬘🬙🬚🬛🬜🬝🬞🬟
echo(U+1FB20  🬠🬡🬢🬣🬤🬥🬦🬧🬨🬩🬪🬫🬬🬭🬮🬯
echo(U+1FB30  🬰🬱🬲🬳🬴🬵🬶🬷🬸🬹🬺🬻🬼🬽🬾🬿
echo(U+1FB40  🭀🭁🭂🭃🭄🭅🭆🭇🭈🭉🭊🭋🭌🭍🭎🭏
echo(U+1FB50  🭐🭑🭒🭓🭔🭕🭖🭗🭘🭙🭚🭛🭜🭝🭞🭟
echo(U+1FB60  🭠🭡🭢🭣🭤🭥🭦🭧🭨🭩🭪🭫🭬🭭🭮🭯
echo(U+1FB70  🭰🭱🭲🭳🭴🭵🭶🭷🭸🭹🭺🭻🭼🭽🭾🭿
echo(U+1FB80  🮀🮁🮂🮃🮄🮅🮆🮇🮈🮉🮊🮋🮌🮍🮎🮏
echo(U+1FB90  🮐🮑🮒🮓🮔🮕🮖🮗🮘🮙🮚🮛🮜🮝🮞🮟
echo(U+1FBA0  🮠🮡🮢🮣🮤🮥🮦🮧🮨🮩🮪🮫🮬🮭🮮🮯
echo(U+1FBB0  🮰🮱🮲🮳🮴🮵🮶🮷🮸🮹🮺🮻🮼🮽🮾🮿
echo(U+1FBC0  🯀🯁🯂🯃🯄🯅🯆🯇🯈🯉🯊🯋🯌🯍🯎🯏
echo(U+1FBD0  🯐🯑🯒🯓🯔🯕🯖🯗🯘🯙🯚🯛🯜🯝🯞🯟
echo(U+1FBE0  🯠🯡🯢🯣🯤🯥🯦🯧🯨🯩🯪🯫🯬🯭🯮🯯
echo(U+1FBF0  🯰🯱🯲🯳🯴🯵🯶🯷🯸🯹🯺🯻🯼🯽🯾🯿
echo(Unassigned slots may show tofu; glyph availability depends on Unicode/font version.
echo(
echo(=== Complete braille patterns U+2800-28FF ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(U+2800  ⠀⠁⠂⠃⠄⠅⠆⠇⠈⠉⠊⠋⠌⠍⠎⠏
echo(U+2810  ⠐⠑⠒⠓⠔⠕⠖⠗⠘⠙⠚⠛⠜⠝⠞⠟
echo(U+2820  ⠠⠡⠢⠣⠤⠥⠦⠧⠨⠩⠪⠫⠬⠭⠮⠯
echo(U+2830  ⠰⠱⠲⠳⠴⠵⠶⠷⠸⠹⠺⠻⠼⠽⠾⠿
echo(U+2840  ⡀⡁⡂⡃⡄⡅⡆⡇⡈⡉⡊⡋⡌⡍⡎⡏
echo(U+2850  ⡐⡑⡒⡓⡔⡕⡖⡗⡘⡙⡚⡛⡜⡝⡞⡟
echo(U+2860  ⡠⡡⡢⡣⡤⡥⡦⡧⡨⡩⡪⡫⡬⡭⡮⡯
echo(U+2870  ⡰⡱⡲⡳⡴⡵⡶⡷⡸⡹⡺⡻⡼⡽⡾⡿
echo(U+2880  ⢀⢁⢂⢃⢄⢅⢆⢇⢈⢉⢊⢋⢌⢍⢎⢏
echo(U+2890  ⢐⢑⢒⢓⢔⢕⢖⢗⢘⢙⢚⢛⢜⢝⢞⢟
echo(U+28A0  ⢠⢡⢢⢣⢤⢥⢦⢧⢨⢩⢪⢫⢬⢭⢮⢯
echo(U+28B0  ⢰⢱⢲⢳⢴⢵⢶⢷⢸⢹⢺⢻⢼⢽⢾⢿
echo(U+28C0  ⣀⣁⣂⣃⣄⣅⣆⣇⣈⣉⣊⣋⣌⣍⣎⣏
echo(U+28D0  ⣐⣑⣒⣓⣔⣕⣖⣗⣘⣙⣚⣛⣜⣝⣞⣟
echo(U+28E0  ⣠⣡⣢⣣⣤⣥⣦⣧⣨⣩⣪⣫⣬⣭⣮⣯
echo(U+28F0  ⣰⣱⣲⣳⣴⣵⣶⣷⣸⣹⣺⣻⣼⣽⣾⣿
echo(Correct: dots stay on a consistent 2 by 4 lattice; U+2800 is blank.
echo(
echo(=== Powerline and Nerd Font ^(requires a patched Nerd Font^) ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(Full requested PUA span; unused slots depend on font/version.
echo(U+E0A0  
echo(U+E0B0  
echo(U+E0C0  
echo(U+E0D0  
echo([30;44m  main [34;42m[30m ~/Voyager7 [32;43m[30m ✔ 0 [33;49m[0m
echo(Arrows:      rounded:      flame:    
echo(Pixelated:      trapezoid:  
echo(Nerd icons:  terminal   folder   branch   git   Rust
echo(Correct with matching font: segment boundaries meet backgrounds without gaps.
echo(
echo(=== SGR styles ^(extended styles optional^) ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo([1mbold ^| ABC abc 012 العربية é ───[0m
echo([2mdim ^| ABC abc 012 العربية é ───[0m
echo([3mitalic ^| ABC abc 012 العربية é ───[0m
echo([4munderline ^| ABC abc 012 العربية é ───[0m
echo([4:1msingle 4:1 ^| ABC abc 012 العربية é ───[0m
echo([4:2mdouble 4:2 ^| ABC abc 012 العربية é ───[0m
echo([4:3mcurly 4:3 ^| ABC abc 012 العربية é ───[0m
echo([4:4mdotted 4:4 ^| ABC abc 012 العربية é ───[0m
echo([4:5mdashed 4:5 ^| ABC abc 012 العربية é ───[0m
echo([4;58;2;255;80;0morange underline 58 ^| ABC abc 012 العربية é ───[0m
echo([5mblink ^(may be steady^) ^| ABC abc 012 العربية é ───[0m
echo([7minverse ^| ABC abc 012 العربية é ───[0m
echo([8minvisible ^(blank sample^) ^| ABC abc 012 العربية é ───[0m
echo([9mstrikethrough ^| ABC abc 012 العربية é ───[0m
echo([53moverline ^| ABC abc 012 العربية é ───[0m
echo(Invisible between bars: ^|[8mSECRET[28m^| ^<- six blank cells
echo(Correct: each following row returns to default style; extended styles may be ignored.
echo(
echo(=== Programming ligatures and OSC 8 hyperlink ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(-^> =^> != === ^<= ^>= :: ...  == !== ^<=^> ^<- --^> ^<-^> := ^&^& ^|^| ++ -- **
echo(Correct: ligatures ^(if enabled in font^) retain the original total cell advance.
echo(]8;;https://example.com/\Open example.com ^(OSC 8, optional^)]8;;\
echo(After link: ordinary text, no leaked hyperlink.
echo(
echo(=== Wide character at the right edge ^(set width to 80^) ===
echo(1234567890123456789012345678901234567890123456789012345678901234567890
echo(At 80 columns: 79 ASCII cells then a wide CJK glyph; it must move intact.
echo(1234567890123456789012345678901234567890123456789012345678901234567890123456789界^|END
echo(At 80 columns: 78 ASCII cells then a wide glyph fitting exactly.
echo(123456789012345678901234567890123456789012345678901234567890123456789012345678界^|END
echo(Correct: no half glyph, overwritten neighbour or missing END; also resize.
if /i not "%~1"=="--no-pause" (
  echo(
  set /p "RENDERING_REPLY=Press Enter to finish. "
)
<nul set /p "=%RENDERING_ESC%[0m"
if defined RENDERING_CODEPAGE chcp %RENDERING_CODEPAGE% >nul
endlocal
exit /b 0
__VOYAGER7_BATCH__

# The entry wrapper removes CRLF before Bash parses this section.
printf '\033[2J\033[H'
printf '%s\n' ''
printf '%s\n' '=== Original samples (all prior cases retained) ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'Box drawing: every solid border should connect.'
printf '%s\n' '┌──────────────────────────────┐'
printf '%s\n' '│ Light                        │'
printf '%s\n' '├──────────────┬───────────────┤'
printf '%s\n' '│              │               │'
printf '%s\n' '└──────────────┴───────────────┘'
printf '%s\n' '┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓'
printf '%s\n' '┃ Heavy                        ┃'
printf '%s\n' '┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛'
printf '%s\n' '╔══════════════════════════════╗'
printf '%s\n' '║ Double                       ║'
printf '%s\n' '╚══════════════════════════════╝'
printf '%s\n' ''
printf '%s\n' 'Emoji (each group should align with the closing | below):'
printf '%s\n' '|😀😁😂🤣😊😉😍🫣🤯🥳|'
printf '%s\n' '|👍👎🙌🤝✌️🤟🤲🙏👋🤌|'
printf '%s\n' '|🐶🐱🐭🐹🐰🦊🐻🐼🐨🦁|'
printf '%s\n' '|🌸🌻🌲🌴🌵🌊🌞🌧️🌈❄️|'
printf '%s\n' '|🍎🍌🍕🍔🍣🍩🍪☕🍷🍺|'
printf '%s\n' '|🚗🚲✈️🚀⌚💡📱💻🔑🧭|'
printf '%s\n' '|12345678901234567890|'
printf '%s\n' '❤️💔⭐⚡🔥❗✅🔒🎯🎵'
printf '%s\n' ''
printf '%s\n' 'Presentation selectors:'
printf '%s\n' 'Bare lightning (configured font): ⚡'
printf '%s\n' 'Explicit text:  ⚡︎ ❤︎ ✈︎'
printf '%s\n' 'Explicit emoji: ⚡️ ❤️ ✈️'
printf '%s\n' 'Mixed: ❤︎❤️❤︎❤️'
printf '%s\n' ''
printf '%s\n' '[1mBold emoji: 😀👍🐱❤️✈️[0m'
printf '%s\n' '[42m[30m Powerline arrows [49m[32m[0m'
printf '%s\n' '[32m[42m[30m Same font glyphs [0m'
printf '%s\n' '[31m┌──── red border ────┐[0m'
printf '%s\n' '[31m│                    │[0m'
printf '%s\n' '[31m└────────────────────┘[0m'
printf '%s\n' ''
printf '%s\n' '=== Arabic, Persian, Urdu and Hebrew ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'Logical Unicode text: compare joining, mark placement and BiDi policy.'
printf '%s\n' 'Isolated letters: ا ب ت ث ج ح خ د ر س ش ص ض ط ظ ع غ ف ق ك ل م ن ه و ي'
printf '%s\n' 'Joined words: العربية مرحبا بالعالم ببب تتت سسس ممم'
printf '%s\n' 'Lam-alef: لا لأ لإ لآ   presentation forms: ﻻ ﻷ ﻹ ﻵ'
printf '%s\n' 'Harakat: اَلْعَرَبِيَّةُ مُحَمَّدٌ بِسْمِ اللَّهِ'
printf '%s\n' 'Arabic digits: ٠١٢٣٤٥٦٧٨٩   Persian digits: ۰۱۲۳۴۵۶۷۸۹'
printf '%s\n' 'Persian: پ چ ژ گ ک ی فارسی   Urdu: ٹ ڈ ڑ ں ھ ہ ے اردو'
printf '%s\n' 'Hebrew: שלום עולם שָׁלוֹם עוֹלָם  אבגדהוזחטיכלמנסעפצקרשת'
printf '%s\n' 'LTR [العربية 123, 45.67!] / file.txt (שלום 2026) END'
printf '%s\n' 'العربية: Voyager7 (v1.2), 123 + ٤٥٦ = ? البريد user@example.com'
printf '%s\n' 'Explicit RLI isolate: [⁧العربية 123 (أ)⁩] / LTR end'
printf '%s\n' 'Correct: joining/marks stay with their bases; BiDi ordering varies by terminal.'
printf '%s\n' ''
printf '%s\n' '=== World scripts and CJK cell alignment ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'Columns: each CJK/Hangul row has ten wide glyphs (20 cells).'
printf '%s\n' '|12345678901234567890|'
printf '%s\n' '|中文日本語漢字天地人|'
printf '%s\n' '|가나다라마바사아자차|'
printf '%s\n' 'Hangul composition: 한글 / 한글'
printf '%s\n' 'Devanagari: हिन्दी क्ष त्र ज्ञ कि की कु कू के कै को कौ'
printf '%s\n' 'Thai: ภาษาไทย กิ กี กึ กื กุ กู ก่ ก้ ก๊ ก๋ น้ำ'
printf '%s\n' 'Tamil: தமிழ் கி கீ கு கூ கெ கே கை கொ கோ கௌ'
printf '%s\n' 'Greek: ΑΒΓΔΕΖΗΘ αβγδεζηθ άέήίόύώ ΐ ΰ'
printf '%s\n' 'Cyrillic: АБВГДЕЁЖЗИЙКЛМНОП абвгдеёжзийклмноп Україна'
printf '%s\n' 'Correct: marks attach without phantom cells; wide right bars meet the ruler.'
printf '%s\n' ''
printf '%s\n' '=== Latin-1 and Latin Extended A-G / Additional ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'U+0080-009F are C1 controls, deliberately not emitted.'
printf '%s\n' 'NBSP U+00A0 and soft hyphen U+00AD may be invisible.'
printf '%s\n' 'U+00A0   ¡¢£¤¥¦§¨©ª«¬­®¯'
printf '%s\n' 'U+00B0  °±²³´µ¶·¸¹º»¼½¾¿'
printf '%s\n' 'U+00C0  ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏ'
printf '%s\n' 'U+00D0  ÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞß'
printf '%s\n' 'U+00E0  àáâãäåæçèéêëìíîï'
printf '%s\n' 'U+00F0  ðñòóôõö÷øùúûüýþÿ'
printf '%s\n' 'U+0100  ĀāĂăĄąĆćĈĉĊċČčĎď'
printf '%s\n' 'U+0110  ĐđĒēĔĕĖėĘęĚěĜĝĞğ'
printf '%s\n' 'U+0120  ĠġĢģĤĥĦħĨĩĪīĬĭĮį'
printf '%s\n' 'U+0130  İıĲĳĴĵĶķĸĹĺĻļĽľĿ'
printf '%s\n' 'U+0140  ŀŁłŃńŅņŇňŉŊŋŌōŎŏ'
printf '%s\n' 'U+0150  ŐőŒœŔŕŖŗŘřŚśŜŝŞş'
printf '%s\n' 'U+0160  ŠšŢţŤťŦŧŨũŪūŬŭŮů'
printf '%s\n' 'U+0170  ŰűŲųŴŵŶŷŸŹźŻżŽžſ'
printf '%s\n' 'U+0180  ƀƁƂƃƄƅƆƇƈƉƊƋƌƍƎƏ'
printf '%s\n' 'U+0190  ƐƑƒƓƔƕƖƗƘƙƚƛƜƝƞƟ'
printf '%s\n' 'U+01A0  ƠơƢƣƤƥƦƧƨƩƪƫƬƭƮƯ'
printf '%s\n' 'U+01B0  ưƱƲƳƴƵƶƷƸƹƺƻƼƽƾƿ'
printf '%s\n' 'U+01C0  ǀǁǂǃǄǅǆǇǈǉǊǋǌǍǎǏ'
printf '%s\n' 'U+01D0  ǐǑǒǓǔǕǖǗǘǙǚǛǜǝǞǟ'
printf '%s\n' 'U+01E0  ǠǡǢǣǤǥǦǧǨǩǪǫǬǭǮǯ'
printf '%s\n' 'U+01F0  ǰǱǲǳǴǵǶǷǸǹǺǻǼǽǾǿ'
printf '%s\n' 'U+0200  ȀȁȂȃȄȅȆȇȈȉȊȋȌȍȎȏ'
printf '%s\n' 'U+0210  ȐȑȒȓȔȕȖȗȘșȚțȜȝȞȟ'
printf '%s\n' 'U+0220  ȠȡȢȣȤȥȦȧȨȩȪȫȬȭȮȯ'
printf '%s\n' 'U+0230  ȰȱȲȳȴȵȶȷȸȹȺȻȼȽȾȿ'
printf '%s\n' 'U+0240  ɀɁɂɃɄɅɆɇɈɉɊɋɌɍɎɏ'
printf '%s\n' 'Latin Extended Additional'
printf '%s\n' 'U+1E00  ḀḁḂḃḄḅḆḇḈḉḊḋḌḍḎḏ'
printf '%s\n' 'U+1E10  ḐḑḒḓḔḕḖḗḘḙḚḛḜḝḞḟ'
printf '%s\n' 'U+1E20  ḠḡḢḣḤḥḦḧḨḩḪḫḬḭḮḯ'
printf '%s\n' 'U+1E30  ḰḱḲḳḴḵḶḷḸḹḺḻḼḽḾḿ'
printf '%s\n' 'U+1E40  ṀṁṂṃṄṅṆṇṈṉṊṋṌṍṎṏ'
printf '%s\n' 'U+1E50  ṐṑṒṓṔṕṖṗṘṙṚṛṜṝṞṟ'
printf '%s\n' 'U+1E60  ṠṡṢṣṤṥṦṧṨṩṪṫṬṭṮṯ'
printf '%s\n' 'U+1E70  ṰṱṲṳṴṵṶṷṸṹṺṻṼṽṾṿ'
printf '%s\n' 'U+1E80  ẀẁẂẃẄẅẆẇẈẉẊẋẌẍẎẏ'
printf '%s\n' 'U+1E90  ẐẑẒẓẔẕẖẗẘẙẚẛẜẝẞẟ'
printf '%s\n' 'U+1EA0  ẠạẢảẤấẦầẨẩẪẫẬậẮắ'
printf '%s\n' 'U+1EB0  ẰằẲẳẴẵẶặẸẹẺẻẼẽẾế'
printf '%s\n' 'U+1EC0  ỀềỂểỄễỆệỈỉỊịỌọỎỏ'
printf '%s\n' 'U+1ED0  ỐốỒồỔổỖỗỘộỚớỜờỞở'
printf '%s\n' 'U+1EE0  ỠỡỢợỤụỦủỨứỪừỬửỮữ'
printf '%s\n' 'U+1EF0  ỰựỲỳỴỵỶỷỸỹỺỻỼỽỾỿ'
printf '%s\n' 'Latin Extended C'
printf '%s\n' 'U+2C60  ⱠⱡⱢⱣⱤⱥⱦⱧⱨⱩⱪⱫⱬⱭⱮⱯ'
printf '%s\n' 'U+2C70  ⱰⱱⱲⱳⱴⱵⱶⱷⱸⱹⱺⱻⱼⱽⱾⱿ'
printf '%s\n' 'Latin Extended D'
printf '%s\n' 'U+A720  ꜠꜡ꜢꜣꜤꜥꜦꜧꜨꜩꜪꜫꜬꜭꜮꜯ'
printf '%s\n' 'U+A730  ꜰꜱꜲꜳꜴꜵꜶꜷꜸꜹꜺꜻꜼꜽꜾꜿ'
printf '%s\n' 'U+A740  ꝀꝁꝂꝃꝄꝅꝆꝇꝈꝉꝊꝋꝌꝍꝎꝏ'
printf '%s\n' 'U+A750  ꝐꝑꝒꝓꝔꝕꝖꝗꝘꝙꝚꝛꝜꝝꝞꝟ'
printf '%s\n' 'U+A760  ꝠꝡꝢꝣꝤꝥꝦꝧꝨꝩꝪꝫꝬꝭꝮꝯ'
printf '%s\n' 'U+A770  ꝰꝱꝲꝳꝴꝵꝶꝷꝸꝹꝺꝻꝼꝽꝾꝿ'
printf '%s\n' 'U+A780  ꞀꞁꞂꞃꞄꞅꞆꞇꞈ꞉꞊ꞋꞌꞍꞎꞏ'
printf '%s\n' 'U+A790  ꞐꞑꞒꞓꞔꞕꞖꞗꞘꞙꞚꞛꞜꞝꞞꞟ'
printf '%s\n' 'U+A7A0  ꞠꞡꞢꞣꞤꞥꞦꞧꞨꞩꞪꞫꞬꞭꞮꞯ'
printf '%s\n' 'U+A7B0  ꞰꞱꞲꞳꞴꞵꞶꞷꞸꞹꞺꞻꞼꞽꞾꞿ'
printf '%s\n' 'U+A7C0  ꟀꟁꟂꟃꟄꟅꟆꟇꟈꟉꟊꟋꟌꟍ꟎꟏'
printf '%s\n' 'U+A7D0  Ꟑꟑ꟒ꟓ꟔ꟕꟖꟗꟘꟙꟚꟛꟜ꟝꟞꟟'
printf '%s\n' 'U+A7E0  ꟠꟡꟢꟣꟤꟥꟦꟧꟨꟩꟪꟫꟬꟭꟮꟯'
printf '%s\n' 'U+A7F0  ꟰꟱ꟲꟳꟴꟵꟶꟷꟸꟹꟺꟻꟼꟽꟾꟿ'
printf '%s\n' 'Latin Extended E'
printf '%s\n' 'U+AB30  ꬰꬱꬲꬳꬴꬵꬶꬷꬸꬹꬺꬻꬼꬽꬾꬿ'
printf '%s\n' 'U+AB40  ꭀꭁꭂꭃꭄꭅꭆꭇꭈꭉꭊꭋꭌꭍꭎꭏ'
printf '%s\n' 'U+AB50  ꭐꭑꭒꭓꭔꭕꭖꭗꭘꭙꭚ꭛ꭜꭝꭞꭟ'
printf '%s\n' 'U+AB60  ꭠꭡꭢꭣꭤꭥꭦꭧꭨꭩ꭪꭫꭬꭭꭮꭯'
printf '%s\n' 'Latin Extended F'
printf '%s\n' 'U+10780  𐞀𐞁𐞂𐞃𐞄𐞅𐞆𐞇𐞈𐞉𐞊𐞋𐞌𐞍𐞎𐞏'
printf '%s\n' 'U+10790  𐞐𐞑𐞒𐞓𐞔𐞕𐞖𐞗𐞘𐞙𐞚𐞛𐞜𐞝𐞞𐞟'
printf '%s\n' 'U+107A0  𐞠𐞡𐞢𐞣𐞤𐞥𐞦𐞧𐞨𐞩𐞪𐞫𐞬𐞭𐞮𐞯'
printf '%s\n' 'U+107B0  𐞰𐞱𐞲𐞳𐞴𐞵𐞶𐞷𐞸𐞹𐞺𐞻𐞼𐞽𐞾𐞿'
printf '%s\n' 'Latin Extended G (unassigned slots may be blank/tofu)'
printf '%s\n' 'U+1DF00  𝼀𝼁𝼂𝼃𝼄𝼅𝼆𝼇𝼈𝼉𝼊𝼋𝼌𝼍𝼎𝼏'
printf '%s\n' 'U+1DF10  𝼐𝼑𝼒𝼓𝼔𝼕𝼖𝼗𝼘𝼙𝼚𝼛𝼜𝼝𝼞𝼟'
printf '%s\n' 'U+1DF20  𝼠𝼡𝼢𝼣𝼤𝼥𝼦𝼧𝼨𝼩𝼪𝼫𝼬𝼭𝼮𝼯'
printf '%s\n' 'U+1DF30  𝼰𝼱𝼲𝼳𝼴𝼵𝼶𝼷𝼸𝼹𝼺𝼻𝼼𝼽𝼾𝼿'
printf '%s\n' 'U+1DF40  𝽀𝽁𝽂𝽃𝽄𝽅𝽆𝽇𝽈𝽉𝽊𝽋𝽌𝽍𝽎𝽏'
printf '%s\n' 'U+1DF50  𝽐𝽑𝽒𝽓𝽔𝽕𝽖𝽗𝽘𝽙𝽚𝽛𝽜𝽝𝽞𝽟'
printf '%s\n' 'U+1DF60  𝽠𝽡𝽢𝽣𝽤𝽥𝽦𝽧𝽨𝽩𝽪𝽫𝽬𝽭𝽮𝽯'
printf '%s\n' 'U+1DF70  𝽰𝽱𝽲𝽳𝽴𝽵𝽶𝽷𝽸𝽹𝽺𝽻𝽼𝽽𝽾𝽿'
printf '%s\n' 'U+1DF80  𝾀𝾁𝾂𝾃𝾄𝾅𝾆𝾇𝾈𝾉𝾊𝾋𝾌𝾍𝾎𝾏'
printf '%s\n' 'U+1DF90  𝾐𝾑𝾒𝾓𝾔𝾕𝾖𝾗𝾘𝾙𝾚𝾛𝾜𝾝𝾞𝾟'
printf '%s\n' 'U+1DFA0  𝾠𝾡𝾢𝾣𝾤𝾥𝾦𝾧𝾨𝾩𝾪𝾫𝾬𝾭𝾮𝾯'
printf '%s\n' 'U+1DFB0  𝾰𝾱𝾲𝾳𝾴𝾵𝾶𝾷𝾸𝾹𝾺𝾻𝾼𝾽𝾾𝾿'
printf '%s\n' 'U+1DFC0  𝿀𝿁𝿂𝿃𝿄𝿅𝿆𝿇𝿈𝿉𝿊𝿋𝿌𝿍𝿎𝿏'
printf '%s\n' 'U+1DFD0  𝿐𝿑𝿒𝿓𝿔𝿕𝿖𝿗𝿘𝿙𝿚𝿛𝿜𝿝𝿞𝿟'
printf '%s\n' 'U+1DFE0  𝿠𝿡𝿢𝿣𝿤𝿥𝿦𝿧𝿨𝿩𝿪𝿫𝿬𝿭𝿮𝿯'
printf '%s\n' 'U+1DFF0  𝿰𝿱𝿲𝿳𝿴𝿵𝿶𝿷𝿸𝿹𝿺𝿻𝿼𝿽𝿾𝿿'
printf '%s\n' ''
printf '%s\n' '=== Combining, zero-width and emoji clusters ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'Precomposed / decomposed: é / é   Å / Å   ñ / ñ   ö / ö'
printf '%s\n' 'Stacked: ạ́ ế o̸ x⃗ n̈́   leading mark on dotted circle: ◌́'
printf '%s\n' 'ZWNJ / ZWJ: می‌روم / می‍روم   Latin: A‌B A‍B'
printf '%s\n' 'ZWJ: 👩‍💻 👨‍👩‍👧‍👦 🏳️‍🌈 👩‍🚀 👨‍❤️‍👨'
printf '%s\n' 'Flags: 🇱🇧 🇺🇸 🇯🇵 🇺🇳   skin tones: 👍🏻 👍🏼 👍🏽 👍🏾 👍🏿 👩🏽‍💻'
printf '%s\n' 'Keycaps: 0️⃣ 1️⃣ 2️⃣ 9️⃣ #️⃣ *️⃣'
printf '%s\n' 'VS15 text: ☎︎ ☀︎ ♥︎ ⚙︎   VS16 emoji: ☎️ ☀️ ♥️ ⚙️'
printf '%s\n' '|éééééééééé| <- ten cells, same bar column below'
printf '%s\n' '|1234567890|'
printf '%s\n' 'Correct: no detached accents; supported ZWJ sequences form single clusters.'
printf '%s\n' 'Emoji width/presentation varies with fonts and terminal Unicode version.'
printf '%s\n' ''
printf '%s\n' '=== Complete box drawing U+2500-257F ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'U+2500  ─━│┃┄┅┆┇┈┉┊┋┌┍┎┏'
printf '%s\n' 'U+2510  ┐┑┒┓└┕┖┗┘┙┚┛├┝┞┟'
printf '%s\n' 'U+2520  ┠┡┢┣┤┥┦┧┨┩┪┫┬┭┮┯'
printf '%s\n' 'U+2530  ┰┱┲┳┴┵┶┷┸┹┺┻┼┽┾┿'
printf '%s\n' 'U+2540  ╀╁╂╃╄╅╆╇╈╉╊╋╌╍╎╏'
printf '%s\n' 'U+2550  ═║╒╓╔╕╖╗╘╙╚╛╜╝╞╟'
printf '%s\n' 'U+2560  ╠╡╢╣╤╥╦╧╨╩╪╫╬╭╮╯'
printf '%s\n' 'U+2570  ╰╱╲╳╴╵╶╷╸╹╺╻╼╽╾╿'
printf '%s\n' '╭──────╮ ┏━━━━━━┓ ╔══════╗ ┌──╥──┐'
printf '%s\n' '│round │ ┃heavy ┃ ║double║ │  ║  │'
printf '%s\n' '╰──────╯ ┗━━━━━━┛ ╚══════╝ ╞══╬══╡'
printf '%s\n' '┌┄┄┄┄┄┄┐ ┏┅┅┅┅┅┅┓        │  ║  │'
printf '%s\n' '┆ dash ┆ ┇ dash ┇        └──╨──┘'
printf '%s\n' '└┄┄┄┄┄┄┘ ┗┅┅┅┅┅┅┛'
printf '%s\n' 'Correct: solid joins touch, double lines stay parallel, dashes stay distinct.'
printf '%s\n' ''
printf '%s\n' '=== Blocks, shades, quadrants and geometric shapes ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'U+2580  ▀▁▂▃▄▅▆▇█▉▊▋▌▍▎▏'
printf '%s\n' 'U+2590  ▐░▒▓▔▕▖▗▘▙▚▛▜▝▞▟'
printf '%s\n' 'U+25A0  ■□▢▣▤▥▦▧▨▩▪▫▬▭▮▯'
printf '%s\n' 'U+25B0  ▰▱▲△▴▵▶▷▸▹►▻▼▽▾▿'
printf '%s\n' 'U+25C0  ◀◁◂◃◄◅◆◇◈◉◊○◌◍◎●'
printf '%s\n' 'U+25D0  ◐◑◒◓◔◕◖◗◘◙◚◛◜◝◞◟'
printf '%s\n' 'U+25E0  ◠◡◢◣◤◥◦◧◨◩◪◫◬◭◮◯'
printf '%s\n' 'U+25F0  ◰◱◲◳◴◵◶◷◸◹◺◻◼◽◾◿'
printf '%s\n' '████████████████ ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓ ▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒ ░░░░░░░░░░░░░░░░'
printf '%s\n' '▛▀▀▀▀▜ ▗▄▄▄▄▖ ▙▄▄▄▄▟ ▐▌▐▌▐▌'
printf '%s\n' 'Correct: full blocks tile without seams; shades have uniform density.'
printf '%s\n' ''
printf '%s\n' '=== Sextants and legacy computing (font support varies) ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'All sextants U+1FB00-1FB3B; remaining legacy block follows.'
printf '%s\n' 'U+1FB00  🬀🬁🬂🬃🬄🬅🬆🬇🬈🬉🬊🬋🬌🬍🬎🬏'
printf '%s\n' 'U+1FB10  🬐🬑🬒🬓🬔🬕🬖🬗🬘🬙🬚🬛🬜🬝🬞🬟'
printf '%s\n' 'U+1FB20  🬠🬡🬢🬣🬤🬥🬦🬧🬨🬩🬪🬫🬬🬭🬮🬯'
printf '%s\n' 'U+1FB30  🬰🬱🬲🬳🬴🬵🬶🬷🬸🬹🬺🬻🬼🬽🬾🬿'
printf '%s\n' 'U+1FB40  🭀🭁🭂🭃🭄🭅🭆🭇🭈🭉🭊🭋🭌🭍🭎🭏'
printf '%s\n' 'U+1FB50  🭐🭑🭒🭓🭔🭕🭖🭗🭘🭙🭚🭛🭜🭝🭞🭟'
printf '%s\n' 'U+1FB60  🭠🭡🭢🭣🭤🭥🭦🭧🭨🭩🭪🭫🭬🭭🭮🭯'
printf '%s\n' 'U+1FB70  🭰🭱🭲🭳🭴🭵🭶🭷🭸🭹🭺🭻🭼🭽🭾🭿'
printf '%s\n' 'U+1FB80  🮀🮁🮂🮃🮄🮅🮆🮇🮈🮉🮊🮋🮌🮍🮎🮏'
printf '%s\n' 'U+1FB90  🮐🮑🮒🮓🮔🮕🮖🮗🮘🮙🮚🮛🮜🮝🮞🮟'
printf '%s\n' 'U+1FBA0  🮠🮡🮢🮣🮤🮥🮦🮧🮨🮩🮪🮫🮬🮭🮮🮯'
printf '%s\n' 'U+1FBB0  🮰🮱🮲🮳🮴🮵🮶🮷🮸🮹🮺🮻🮼🮽🮾🮿'
printf '%s\n' 'U+1FBC0  🯀🯁🯂🯃🯄🯅🯆🯇🯈🯉🯊🯋🯌🯍🯎🯏'
printf '%s\n' 'U+1FBD0  🯐🯑🯒🯓🯔🯕🯖🯗🯘🯙🯚🯛🯜🯝🯞🯟'
printf '%s\n' 'U+1FBE0  🯠🯡🯢🯣🯤🯥🯦🯧🯨🯩🯪🯫🯬🯭🯮🯯'
printf '%s\n' 'U+1FBF0  🯰🯱🯲🯳🯴🯵🯶🯷🯸🯹🯺🯻🯼🯽🯾🯿'
printf '%s\n' 'Unassigned slots may show tofu; glyph availability depends on Unicode/font version.'
printf '%s\n' ''
printf '%s\n' '=== Complete braille patterns U+2800-28FF ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'U+2800  ⠀⠁⠂⠃⠄⠅⠆⠇⠈⠉⠊⠋⠌⠍⠎⠏'
printf '%s\n' 'U+2810  ⠐⠑⠒⠓⠔⠕⠖⠗⠘⠙⠚⠛⠜⠝⠞⠟'
printf '%s\n' 'U+2820  ⠠⠡⠢⠣⠤⠥⠦⠧⠨⠩⠪⠫⠬⠭⠮⠯'
printf '%s\n' 'U+2830  ⠰⠱⠲⠳⠴⠵⠶⠷⠸⠹⠺⠻⠼⠽⠾⠿'
printf '%s\n' 'U+2840  ⡀⡁⡂⡃⡄⡅⡆⡇⡈⡉⡊⡋⡌⡍⡎⡏'
printf '%s\n' 'U+2850  ⡐⡑⡒⡓⡔⡕⡖⡗⡘⡙⡚⡛⡜⡝⡞⡟'
printf '%s\n' 'U+2860  ⡠⡡⡢⡣⡤⡥⡦⡧⡨⡩⡪⡫⡬⡭⡮⡯'
printf '%s\n' 'U+2870  ⡰⡱⡲⡳⡴⡵⡶⡷⡸⡹⡺⡻⡼⡽⡾⡿'
printf '%s\n' 'U+2880  ⢀⢁⢂⢃⢄⢅⢆⢇⢈⢉⢊⢋⢌⢍⢎⢏'
printf '%s\n' 'U+2890  ⢐⢑⢒⢓⢔⢕⢖⢗⢘⢙⢚⢛⢜⢝⢞⢟'
printf '%s\n' 'U+28A0  ⢠⢡⢢⢣⢤⢥⢦⢧⢨⢩⢪⢫⢬⢭⢮⢯'
printf '%s\n' 'U+28B0  ⢰⢱⢲⢳⢴⢵⢶⢷⢸⢹⢺⢻⢼⢽⢾⢿'
printf '%s\n' 'U+28C0  ⣀⣁⣂⣃⣄⣅⣆⣇⣈⣉⣊⣋⣌⣍⣎⣏'
printf '%s\n' 'U+28D0  ⣐⣑⣒⣓⣔⣕⣖⣗⣘⣙⣚⣛⣜⣝⣞⣟'
printf '%s\n' 'U+28E0  ⣠⣡⣢⣣⣤⣥⣦⣧⣨⣩⣪⣫⣬⣭⣮⣯'
printf '%s\n' 'U+28F0  ⣰⣱⣲⣳⣴⣵⣶⣷⣸⣹⣺⣻⣼⣽⣾⣿'
printf '%s\n' 'Correct: dots stay on a consistent 2 by 4 lattice; U+2800 is blank.'
printf '%s\n' ''
printf '%s\n' '=== Powerline and Nerd Font (requires a patched Nerd Font) ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'Full requested PUA span; unused slots depend on font/version.'
printf '%s\n' 'U+E0A0  '
printf '%s\n' 'U+E0B0  '
printf '%s\n' 'U+E0C0  '
printf '%s\n' 'U+E0D0  '
printf '%s\n' '[30;44m  main [34;42m[30m ~/Voyager7 [32;43m[30m ✔ 0 [33;49m[0m'
printf '%s\n' 'Arrows:      rounded:      flame:    '
printf '%s\n' 'Pixelated:      trapezoid:  '
printf '%s\n' 'Nerd icons:  terminal   folder   branch   git   Rust'
printf '%s\n' 'Correct with matching font: segment boundaries meet backgrounds without gaps.'
printf '%s\n' ''
printf '%s\n' '=== SGR styles (extended styles optional) ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' '[1mbold | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[2mdim | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[3mitalic | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[4munderline | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[4:1msingle 4:1 | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[4:2mdouble 4:2 | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[4:3mcurly 4:3 | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[4:4mdotted 4:4 | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[4:5mdashed 4:5 | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[4;58;2;255;80;0morange underline 58 | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[5mblink (may be steady) | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[7minverse | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[8minvisible (blank sample) | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[9mstrikethrough | ABC abc 012 العربية é ───[0m'
printf '%s\n' '[53moverline | ABC abc 012 العربية é ───[0m'
printf '%s\n' 'Invisible between bars: |[8mSECRET[28m| <- six blank cells'
printf '%s\n' 'Correct: each following row returns to default style; extended styles may be ignored.'
printf '%s\n' ''
printf '%s\n' '=== Programming ligatures and OSC 8 hyperlink ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' '-> => != === <= >= :: ...  == !== <=> <- --> <-> := && || ++ -- **'
printf '%s\n' 'Correct: ligatures (if enabled in font) retain the original total cell advance.'
printf '%s\n' ']8;;https://example.com/\Open example.com (OSC 8, optional)]8;;\'
printf '%s\n' 'After link: ordinary text, no leaked hyperlink.'
printf '%s\n' ''
printf '%s\n' '=== Wide character at the right edge (set width to 80) ==='
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890'
printf '%s\n' 'At 80 columns: 79 ASCII cells then a wide CJK glyph; it must move intact.'
printf '%s\n' '1234567890123456789012345678901234567890123456789012345678901234567890123456789界|END'
printf '%s\n' 'At 80 columns: 78 ASCII cells then a wide glyph fitting exactly.'
printf '%s\n' '123456789012345678901234567890123456789012345678901234567890123456789012345678界|END'
printf '%s\n' 'Correct: no half glyph, overwritten neighbour or missing END; also resize.'
if [ "${1-}" != "--no-pause" ]; then
    printf '\nPress Enter to finish. '
    IFS= read -r _ || true
fi
printf '\033[0m'
