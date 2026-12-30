"""Local-only playback and layout tests for the generated viewer. Never changes system audio."""
from pathlib import Path
import argparse, hashlib, json, time
from playwright.sync_api import sync_playwright


def output(dst, data):
    dst.write_text(json.dumps(data,ensure_ascii=False,indent=2,allow_nan=False)+"\n", encoding="utf-8")


def sha(p):
    with p.open('rb') as f: return hashlib.file_digest(f,'sha256').hexdigest()


def check(page, folder, kind, longer, only):
    def ready():
        page.wait_for_function("""() => {let v=document.querySelector('#film');return v.readyState>=2 && !v.seeking && !v.error && !document.querySelector('#play').disabled}""")
    def click(css):
        page.locator(css).click()
        ready()
    def choices(css):
        return page.locator(css+' button').evaluate_all("bs => bs.map(b=>b.dataset.key)")
    def choose(key):
        click('button[data-key='+json.dumps(key)+']')
    def dims():
        return page.locator("#film").evaluate("""video=>({clip:decodeURIComponent(video.currentSrc.split('/').pop()),
           pixel:[video.videoWidth,video.videoHeight], time:video.currentTime, duration:video.duration,
           muted:video.muted, width:video.clientWidth,height:video.clientHeight,
           layout:[document.documentElement.clientWidth,document.documentElement.scrollWidth]})""")
    def shot(target):
        page.locator('#work').evaluate("e => e.scrollIntoView({block:'start',behavior:'instant'})")
        page.screenshot(path=target,animations='disabled')
    ready()
    assert dims()['muted']
    assert kind in ('phone','desk')
    if kind=='phone': click('#mask')
    else: click('#language')
    report=[]
    for group in choices('.choices'):
        choose(group)
        for shape in choices('#format'):
            if page.locator("#format").is_visible():choose(shape)
            for letter in choices('#variants') or ['']:
                if letter:choose(letter)
                for edition in choices('#editions'):
                    choose(edition)
                    click('#first')
                    d=dims()
                    key=d['clip']
                    assert d['layout'][0]==d['layout'][1] and d['width']>0 and d['height']>0, d
                    assert key.endswith('-'+edition.split('-')[1]+'.mp4'),(key,edition)
                    assert d['time']<.1
                    if only and not any(k in key for k in only):continue
                    if kind=='phone' and 'clean' not in key:
                        shot(folder/(key+'-start.jpg'))
                    click('#next')
                    assert .03<dims()['time']<.06, key
                    click('#last')
                    assert 0<d['duration']-dims()['time']<.05,key
                    if kind=='phone' or 'clean' not in key: shot(folder/(key+'-final.jpg'))
                    click('#first')
                    if longer:
                        if kind=='desk' and dims()['muted']:click('#mute')
                        assert dims()['muted']==(kind=='phone'),key
                        d['muted']=dims()['muted']
                        t=time.monotonic()
                        page.locator('#play').click()
                        page.wait_for_function("() => document.querySelector('#film').ended",timeout=int((d['duration']*1.6+10)*1000))
                        d["elapsed_s"]=round(time.monotonic()-t,3)
                        d["result"]=page.locator("#film").evaluate("""video => {let q=video.getVideoPlaybackQuality();return {
                          time:video.currentTime, rate:video.playbackRate, frames:q.totalVideoFrames,
                          dropped:q.droppedVideoFrames, corrupt:q.corruptedVideoFrames||0,
                          audioBytes:video.webkitAudioDecodedByteCount||0}}""")
                        r=d['result']
                        assert r['rate']==1 and abs(r["time"]-d["duration"])<.05 and r['corrupt']==0
                        assert r['frames']+1>=int(d['duration']*30),r
                        assert d["elapsed_s"]+.2>=d['duration'],d
                        print(kind,key,r['frames'],r['dropped'],r['audioBytes'],flush=True)
                    report.append(d)
                    output(folder/'pruefung.json',report)
    return report


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('page',type=Path)
    p.add_argument('out',type=Path)
    p.add_argument('--browser',choices=('chrome','msedge','chromium'),default='chrome')
    p.add_argument('--play',action='store_true')
    p.add_argument('--mode',choices=('desk','phone','both'),default='both')
    p.add_argument('--only',nargs='*')
    a=p.parse_args()
    page=a.page.resolve(strict=True)
    assert page.suffix=='.html' and not a.out.resolve().is_relative_to(Path(__file__).resolve().parents[4])
    a.out.mkdir(exist_ok=False,parents=True)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(channel=a.browser,headless=True,args=['--disable-gpu','--mute-audio','--disable-background-networking'])
        for kind,x,y in [('desk',1440,900),('phone',390,844)]:
            if a.mode not in ('both',kind):continue
            folder=a.out/kind
            folder.mkdir()
            context=browser.new_context(offline=True, viewport={'width':x,'height':y},is_mobile=kind=='phone',has_touch=kind=='phone')
            tab=context.new_page()
            tab.set_default_timeout(12000)
            errors=[]
            tab.on('pageerror',lambda e: errors.append(type(e).__name__))
            tab.goto(page.as_uri())
            report=check(tab,folder,kind,a.play,a.only)
            assert report and not errors,(len(report),errors)
            output(folder/'lauf.json',dict(page_sha256=sha(page),version=browser.version,mode=kind,viewport=[x,y],complete_playback=a.play,errors=errors,clips=len(report)))
            print(kind, len(report), 'checked')
            context.close()
        browser.close()
