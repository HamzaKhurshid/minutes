import os
OUT = os.path.join(os.path.dirname(__file__), "screens")
os.makedirs(OUT, exist_ok=True)

ICONS = {
 "mic": '<path d="M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3z"/><path d="M19 11a7 7 0 0 1-14 0M12 18v3"/>',
 "check": '<path d="M5 12l5 5L20 7"/>',
 "pause": '<path d="M8 5v14M16 5v14"/>',
 "stop": '<rect x="6" y="6" width="12" height="12" rx="2"/>',
 "search": '<circle cx="11" cy="11" r="6"/><path d="M20 20l-4-4"/>',
 "gear": '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M19 5l-2 2M7 17l-2 2"/>',
 "lock": '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
 "download": '<path d="M12 4v11M7 11l5 5 5-5M5 20h14"/>',
 "chip": '<rect x="7" y="7" width="10" height="10" rx="2"/><path d="M10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4"/>',
 "user": '<circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/>',
 "globe": '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>',
 "trash": '<path d="M5 7h14M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>',
 "screen": '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>',
 "folder": '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
}
def ic(n, s=18):
    return f'<svg class="ic" width="{s}" height="{s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{ICONS[n]}</svg>'

CSS = open(os.path.join(os.path.dirname(__file__), "styles.css")).read() if os.path.exists(os.path.join(os.path.dirname(__file__), "styles.css")) else ""

def page(title, body, theme="light"):
    html = f'''<!doctype html><html lang="en" data-theme="{theme}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Rubik:wght@400;500;700&family=Noto+Nastaliq+Urdu:wght@400;500&display=swap">
<link rel="stylesheet" href="../styles.css"></head><body>{body}</body></html>'''
    return html

def write(name, title, body, theme="light"):
    with open(os.path.join(OUT, name + ".html"), "w") as f:
        f.write(page(title, body, theme))

MEETINGS = [("Weekly sync", "Zoom · 42 min · English", "Today"), ("Client call", "Teams · 28 min · Urdu + English", "Today"),
            ("Design review", "Meet · 55 min · English", "Yesterday"), ("Team standup", "Slack · 12 min · Urdu", "Yesterday")]

def sidebar(active=0, recording=False):
    out = '<aside class="side"><div class="brand">MINUTES</div><label class="search">' + ic("search", 16) + '<span>Search all meetings</span></label>'
    last = None
    for i, (n, s, d) in enumerate(MEETINGS):
        if d != last:
            out += f'<h2 class="grp">{d}</h2>'; last = d
        on = " on" if i == active else ""
        rec = '<span class="recdot" aria-label="Recording"></span>' if (recording and i == 0) else ""
        out += f'<button class="m{on}"><b>{n}{rec}</b><small>{s}</small></button>'
    out += f'<div class="sidefoot"><button class="m ghost">{ic("gear",16)}<span>Settings</span></button></div></aside>'
    return out

def window(inner, title="Minutes", w=1440, h=900):
    return f'<div class="win" style="width:{w}px;height:{h}px"><div class="chrome"><i></i><i></i><i></i><span>{title}</span></div><div class="wbody">{inner}</div></div>'

def tabs(active):
    t = ["Transcript", "Summary", "For you"]
    return '<nav class="tabs" role="tablist">' + "".join(f'<button class="tab{" on" if x==active else ""}">{x}</button>' for x in t) + '</nav>'

LINES = [("00:14", "Sara", "Let's start with the release status. Is the build ready for QA?", "آئیے ریلیز کی صورتحال سے شروع کرتے ہیں۔ کیا بلڈ کیو اے کے لیے تیار ہے؟", False),
         ("00:31", "Ali", "Almost. We're waiting on the API changes before we can merge.", "تقریباً۔ ہم مرج سے پہلے API کی تبدیلیوں کا انتظار کر رہے ہیں۔", False),
         ("00:52", "Sara", "<mark>Omar</mark>, can you review the API changes and send feedback by Thursday?", "<mark>عمر</mark>، کیا آپ جمعرات تک API کی تبدیلیاں دیکھ کر رائے بھیج سکتے ہیں؟", True),
         ("01:08", "You", "Sure, I'll review them tomorrow morning.", "جی ضرور، میں کل صبح دیکھ لوں گا۔", False),
         ("01:20", "Nida", "Okay, I'll prepare the QA checklist and share it with the team.", "ٹھیک ہے، میں کیو اے چیک لسٹ تیار کر کے ٹیم کے ساتھ شیئر کر دوں گی۔", False)]

def transcript(lang="en", band=False):
    rows = ""
    for t, who, en, ur, hit in LINES:
        med = '<span class="med" title="You were mentioned"></span>' if hit else ""
        if lang == "en":
            rows += f'<div class="line"><span class="t">{t}</span><span class="who{" me" if who=="You" else ""}">{who}</span><p>{med}{en}</p></div>'
        else:
            rows += f'<div class="line"><span class="t">{t}</span><span class="who{" me" if who=="You" else ""}">{who}</span><p><span class="ur" lang="ur" dir="rtl">{ur}{med if hit else ""}</span></p></div>'
    return rows

def toggle(active):
    return '<div class="seg" role="group" aria-label="Language">' + "".join(f'<button class="{"on" if x==active else ""}">{x}</button>' for x in ["English", "Original"]) + '</div>'

def forme():
    return f'''<aside class="right"><h2 class="grp">For you</h2>
<div class="task"><b>Review the API changes</b><small>Due Thursday · from 00:52</small><button class="btn">Mark done</button></div>
<div class="task"><b>Share QA checklist with Nida</b><small>No date · from 01:20</small><button class="btn ghostb">Mark done</button></div>
<h2 class="grp" style="margin-top:22px">Mentions</h2><div class="task"><small>00:52 Sara asked you to review the API changes.</small></div>
<div class="danger">{""}<button class="del">{ic("trash",16)}Delete transcript</button></div></aside>'''

def main_window(active_tab="Transcript", lang="en", band=False, theme="light", recording=False):
    bandh = '<div class="band" aria-hidden="true"></div>' if band else ""
    recpill = '<span class="rec"><i></i>Recording 12:41</span>' if recording else ""
    if active_tab == "Transcript":
        centre = f'<div class="head"><div><h1>Weekly sync {recpill}</h1><p class="sub">Today 10:30 · Zoom · 4 speakers · example data</p></div>{toggle("English" if lang=="en" else "Original")}</div>{tabs("Transcript")}{bandh}<div class="read">{transcript(lang)}</div>'
        if recording:
            centre = f'<div class="head"><div><h1>Weekly sync {recpill}</h1><p class="sub">Started 10:30 · Zoom · transcript appears when the meeting ends</p></div></div>{tabs("Transcript")}{bandh}<div class="empty"><h2>Listening</h2><p>Your mic and the meeting audio are being captured on this Mac. Nothing leaves it.</p><div class="btnrow"><button class="btn ghostb">Pause</button><button class="btn ghostb">Stop and transcribe</button></div></div>'
        right = forme() if not recording else '<aside class="right"><h2 class="grp">For you</h2><p class="muted">Mentions and action items show up after the meeting.</p></aside>'
    elif active_tab == "Summary":
        centre = f'''<div class="head"><div><h1>Weekly sync</h1><p class="sub">Today 10:30 · Zoom · 4 speakers · example data</p></div>{toggle("English")}</div>{tabs("Summary")}
<div class="read prose"><h2>What was decided</h2><p>The build goes to QA once the API changes are merged. Feedback on the API changes is due Thursday.</p>
<h2>Next steps</h2><ul><li>Omar reviews the API changes and sends feedback by Thursday.</li><li>Nida prepares the QA checklist and shares it with the team.</li></ul>
<h2>Open questions</h2><p>Nobody confirmed a date for the QA start. Ali will follow up once the merge lands.</p></div>'''
        right = forme()
    else:
        centre = f'''<div class="head"><div><h1>For you</h1><p class="sub">Across all meetings · example data</p></div></div>{tabs("For you")}
<div class="read"><div class="tl"><h2 class="grp">Open · 2</h2>
<div class="row3"><div><b>Review the API changes</b><small>Weekly sync · from 00:52 · due Thursday</small></div><button class="btn">Mark done</button></div>
<div class="row3"><div><b>Share QA checklist with Nida</b><small>Weekly sync · from 01:20</small></div><button class="btn ghostb">Mark done</button></div>
<h2 class="grp" style="margin-top:26px">Done · 1</h2>
<div class="row3 done"><div><b>Book the demo room</b><small>Design review · yesterday</small></div><span class="ok">{ic("check",16)}Done</span></div></div></div>'''
        right = '<aside class="right"><h2 class="grp">Mentions</h2><div class="task"><b>Weekly sync</b><small>00:52 Sara: Omar, can you review the API changes…</small></div><div class="task"><b>Client call</b><small>14:05 Ali: Omar will confirm the timeline.</small></div></aside>'
    inner = f'{sidebar(0, recording)}<main class="centre">{centre}</main>{right}'
    return window(inner), theme

def onboarding(step):
    steps = ["Permissions", "Your name", "Profile", "Setup"]
    rail = '<aside class="orail"><div class="brand">MINUTES</div><ol>' + "".join(f'<li class="{"on" if i==step else ("past" if i<step else "")}"><span>{i+1}</span>{s}</li>' for i, s in enumerate(steps)) + '</ol><p class="lock">' + ic("lock", 16) + 'Everything stays on this Mac.</p></aside>'
    if step == 0:
        body = f'''<h1>Let Minutes hear your meetings</h1><p class="lede">Minutes records the meeting audio and your microphone on this Mac. No meeting bot joins your calls.</p>
<div class="perm"><span class="pi">{ic("mic",20)}</span><div><b>Microphone</b><small>So your own voice is captured.</small></div><span class="status ok">{ic("check",16)}Allowed</span></div>
<div class="perm"><span class="pi">{ic("screen",20)}</span><div><b>System audio</b><small>So everyone else in the meeting is captured.</small></div><button class="btn">Allow</button></div>
<div class="perm"><span class="pi">{ic("list",20) if False else ic("folder",20)}</span><div><b>Window titles</b><small>So Minutes can name meetings and spot when one starts.</small></div><button class="btn ghostb">Allow</button></div>
<div class="foot"><span></span><button class="btn">Continue</button></div>'''
    elif step == 1:
        body = f'''<h1>What should Minutes listen for?</h1><p class="lede">When someone says your name, Minutes marks it and lists what you owe. Add every way people say it.</p>
<label class="fld"><span>Your name</span><input value="Omar"></label>
<label class="fld"><span>Other names and spellings</span><div class="chips"><i>Omer</i><i>Omar bhai</i><i lang="ur" dir="rtl" class="ur">عمر</i><i class="add">Add another</i></div></label>
<div class="foot"><button class="btn ghostb">Back</button><button class="btn">Continue</button></div>'''
    elif step == 2:
        def prof(name, size, desc, on, rec=False, warn=""):
            r = '<em class="recm">Recommended for this Mac</em>' if rec else ""
            return f'<button class="prof{" on" if on else ""}"><span class="radio"></span><div><b>{name} {r}</b><small>{desc}</small>{warn}</div><span class="sz">{size}</span></button>'
        body = f'''<h1>Pick how Minutes works on your Mac</h1><p class="lede">We checked this Mac: Apple M2, 16 GB memory. The recommended profile is selected. You can change it later in Settings.</p>
{prof("Quality","about 6 GB","Best accuracy for Urdu and mixed speech. Slower to process.",True,True)}
{prof("Balanced","about 3 GB","Good accuracy, faster. Works well on 8 GB Macs.",False)}
{prof("Lite","under 1 GB","Smallest and quickest. Summaries need the optional cloud mode.",False)}
<div class="foot"><button class="btn ghostb">Back</button><button class="btn">Download and continue</button></div>'''
    else:
        body = f'''<h1>Setting things up</h1><p class="lede">You can close this window. Minutes will start working as soon as the speech model is ready.</p>
<div class="dl"><div class="dlh"><b>Speech model</b><span>1.1 GB of 1.1 GB</span></div><div class="pb"><i style="width:100%"></i></div><small class="ok">{ic("check",14)} Ready. Minutes can transcribe your next meeting.</small></div>
<div class="dl"><div class="dlh"><b>Language model</b><span>2.2 GB of 4.7 GB</span></div><div class="pb"><i style="width:47%"></i></div><small>Downloading in the background. Needed for English translation and summaries.</small></div>
<div class="foot"><span></span><button class="btn">Open Minutes</button></div>'''
    inner = f'{rail}<section class="obody">{body}</section>'
    return f'<div class="desk"><div class="win ow" style="width:1040px;height:700px"><div class="chrome"><i></i><i></i><i></i><span>Welcome to Minutes</span></div><div class="wbody">{inner}</div></div></div>'

def call_backdrop(inner):
    tiles = "".join('<div class="tile"><span>' + n + '</span></div>' for n in ["Sara", "Ali", "Nida", "You"])
    return f'<div class="desk call"><div class="menubar"><b></b><span>Zoom</span><span class="mr">{ic("mic",14)}</span></div><div class="zoom"><div class="tiles">{tiles}</div></div>{inner}</div>'

def prompt_card():
    return f'''<div class="prompt"><div class="ph">{ic("mic",16)}<span>Zoom meeting detected</span></div><p><b>Transcribe this one?</b></p>
<div class="btnrow"><button class="btn">Transcribe</button><button class="btn ghostb">Skip</button></div><label class="remember"><input type="checkbox"> Remember for Zoom</label></div>'''

def pill():
    return f'<div class="pillbar"><div class="pill"><span class="pd"></span><span class="pt">12:41</span><button aria-label="Pause">{ic("pause",16)}</button><button aria-label="Stop">{ic("stop",16)}</button></div><div class="band small" aria-hidden="true"></div></div>'

def ready():
    return f'''<div class="notice"><div class="ph ok">{ic("check",16)}<span>Transcript ready</span></div><p><b>Weekly sync</b></p><small>3 action items for you · 1 mention</small><div class="btnrow"><button class="btn">Open</button></div></div>'''

def menubar_screen():
    drop = f'''<div class="dd"><div class="ddh"><b>Minutes</b><small>Listening for meetings</small></div>
<button class="ddi"><span>Last meeting</span><small>Weekly sync · 3 for you</small></button><button class="ddi"><span>Open Minutes</span></button>
<button class="ddi"><span>Pause meeting detection</span></button><div class="sep"></div><button class="ddi"><span>Settings</span><small>⌘,</small></button><button class="ddi"><span>Quit Minutes</span><small>⌘Q</small></button></div>'''
    return f'<div class="desk"><div class="menubar"><b></b><span>Finder</span><span class="mr">{ic("mic",14)}</span></div>{drop}</div>'

def settings():
    def row(t, d, ctl): return f'<div class="srow"><div><b>{t}</b><small>{d}</small></div>{ctl}</div>'
    sw = lambda on: f'<span class="sw{" on" if on else ""}"><i></i></span>'
    inner = f'''{sidebar(0)}<main class="centre"><div class="head"><div><h1>Settings</h1><p class="sub">Minutes version 0.1 · local only</p></div></div>
<div class="read set"><h2>Meetings</h2>
{row("Ask before transcribing","Show the prompt when a meeting starts.",sw(True))}
{row("Remembered apps","Zoom: always transcribe. Teams: ask each time.",'<button class="btn ghostb">Manage</button>')}
<h2>Your name</h2>{row("Omar","Also listens for Omer, Omar bhai, عمر.",'<button class="btn ghostb">Edit</button>')}
<h2>Models</h2>{row("Profile","Quality · Whisper large-v3 and Qwen 7B · 5.8 GB on disk",'<button class="btn ghostb">Change profile</button>')}
<h2>Storage</h2>{row("Transcript folder","Documents/Minutes/Transcripts",'<button class="btn ghostb">Choose folder</button>')}
{row("Keep meeting audio","Audio is deleted after transcription by default.",sw(False))}
<div class="dz"><button class="del">{ic("trash",16)}Delete all transcripts</button></div></div></main>'''
    return window(inner), "light"

def empty():
    inner = f'''{sidebar(0).replace('class="m on"','class="m"')}<main class="centre"><div class="empty big"><h2>Your meetings will show up here</h2><p>Join a Zoom, Teams, Meet or Slack call. Minutes asks once, then writes the transcript when it ends.</p><button class="btn">Test with a sample meeting</button></div></main>'''
    return window(inner), "light"

screens = {}
screens["01-onboarding-permissions"] = ("Onboarding: permissions", onboarding(0), "light")
screens["02-onboarding-name"] = ("Onboarding: your name", onboarding(1), "light")
screens["03-onboarding-profile"] = ("Onboarding: choose a profile", onboarding(2), "light")
screens["04-onboarding-setup"] = ("Onboarding: setup", onboarding(3), "light")
screens["05-meeting-prompt"] = ("In meeting: prompt", call_backdrop(prompt_card()), "light")
screens["06-meeting-recording"] = ("In meeting: recording", call_backdrop(pill()), "light")
screens["07-meeting-ready"] = ("After meeting: ready", call_backdrop(ready()), "light")
screens["08-menubar"] = ("Menu bar", menubar_screen(), "light")
for k, (t, kw) in {"09-main-transcript": ("Main: transcript", dict()), "10-main-original": ("Main: original text", dict(lang="ur")),
                    "11-main-summary": ("Main: summary", dict(active_tab="Summary")), "12-main-for-you": ("Main: for you", dict(active_tab="For you")),
                    "13-main-recording": ("Main: recording", dict(band=True, recording=True)), "14-main-dark": ("Main: dark mode", dict(theme="dark"))}.items():
    body, th = main_window(**kw)
    screens[k] = (t, body, th)
b, th = settings(); screens["15-settings"] = ("Settings", b, th)
b, th = empty(); screens["16-empty"] = ("Empty state", b, th)

for name, (title, body, theme) in screens.items():
    write(name, title, body, theme)

cards = "".join(f'<a class="bc" href="screens/{n}.html"><span>{t}</span></a>' for n, (t, _, _) in screens.items())
open(os.path.join(os.path.dirname(__file__), "index.html"), "w").write(
    '<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Minutes screens</title><link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Rubik:wght@400;500;700&display=swap"><link rel="stylesheet" href="styles.css"></head>'
    f'<body class="board"><h1>Minutes: all screens</h1><p class="sub">Painted Panel direction. Example data throughout.</p><div class="bgrid">{cards}</div></body></html>')
print(len(screens), "screens")
