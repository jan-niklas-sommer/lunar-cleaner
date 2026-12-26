"""Local-only Chromium headless smoke and screenshots; no runtime JS dependency.

A tiny standard-library CDP websocket client avoids installing browser tooling.
Run from repo root: python -B tools/simulation/browser_smoke.py --chrome <exe>.
A fresh isolated profile is created only for this test and closed at exit.
"""
from __future__ import annotations
import argparse
import base64
import csv
import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import time
from urllib.parse import urlparse
from urllib.request import urlopen


HERE=Path(__file__).resolve().parent
DEFAULT=HERE/"out"/"e193"/"E193-Report.html"


class CDP:
    def __init__(self,url):
        u=urlparse(url)
        assert u.hostname in ("127.0.0.1","localhost")
        self.sock=socket.create_connection((u.hostname,u.port),timeout=15)
        self.sock.settimeout(30)
        self.f=self.sock.makefile("rb")
        path=u.path+("?" + u.query if u.query else "")
        challenge=base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall((f"GET {path} HTTP/1.1\r\nHost: {u.netloc}\r\n"
                           "Connection: Upgrade\r\nUpgrade: websocket\r\n"
                           f"Sec-WebSocket-Key: {challenge}\r\nSec-WebSocket-Version: 13\r\n\r\n").encode())
        status=self.f.readline()
        if b" 101 " not in status:
            raise RuntimeError(f"CDP websocket refused: {status!r}")
        while self.f.readline()!=b"\r\n": pass
        self.seq=0

    def send_frame(self,opcode,payload):
        mask=os.urandom(4)
        n=len(payload)
        header=bytes((128|opcode,128|(n if n<126 else 126 if n<65536 else 127)))
        if n>=126: header+=struct.pack(">H" if n<65536 else ">Q",n)
        self.sock.sendall(header+mask+bytes(c^mask[i%4] for i,c in enumerate(payload)))

    def read_exact(self,n):
        data=self.f.read(n)
        if len(data)!=n: raise EOFError("CDP closed")
        return data

    def message(self):
        parts=[]
        while True:
            a,b=self.read_exact(2); n=b&127; opcode=a&15
            if n==126:n=struct.unpack(">H",self.read_exact(2))[0]
            elif n==127:n=struct.unpack(">Q",self.read_exact(8))[0]
            mask=self.read_exact(4) if b&128 else None
            data=self.read_exact(n)
            if mask:data=bytes(c^mask[i%4] for i,c in enumerate(data))
            if opcode==9: self.send_frame(10,data);continue
            if opcode==8:raise EOFError("CDP close")
            if opcode in (0,1,2): parts.append(data)
            if a&128 and parts:return json.loads(b"".join(parts))

    def call(self,method,**params):
        self.seq+=1; tag=self.seq
        self.send_frame(1,json.dumps(dict(id=tag,method=method,params=params)).encode())
        while True:
            reply=self.message()
            if reply.get("id")!=tag:continue
            if "error" in reply: raise RuntimeError(f"{method}: {reply['error']}")
            return reply.get("result",{})

    def evaluate(self,expression):
        data=self.call("Runtime.evaluate",expression=expression,returnByValue=True,awaitPromise=True)
        if data.get("exceptionDetails"):
            raise RuntimeError(f"JavaScript: {data['exceptionDetails']}")
        return data.get("result",{}).get("value")

    def close(self):
        self.f.close();self.sock.close()


def wait_until(fn,deadline=25):
    start=time.monotonic();last=None
    while time.monotonic()-start<deadline:
        try:
            last=fn()
            if last:return last
        except (OSError,ValueError,RuntimeError) as exc:last=repr(exc)
        time.sleep(.15)
    raise RuntimeError(f"Timed out: {last}")


def smoke(chrome,html,out):
    summary=json.loads((html.parent/"E193-Summary.json").read_text(encoding="utf-8"))
    count=summary["normal"]["runs"];stress=summary["stress"]["runs"]
    out.mkdir(parents=True,exist_ok=True)
    artifacts=[]
    with tempfile.TemporaryDirectory(prefix="e193-browser-",dir=out) as isolated:
        isolated=Path(isolated)
        dl=isolated/"downloads";dl.mkdir()
        prof=isolated/"profile"
        proc=subprocess.Popen([str(chrome),"--headless=new","--disable-gpu",
             "--disable-background-networking","--disable-extensions","--disable-sync","--no-first-run",
             "--no-default-browser-check","--hide-scrollbars","--force-device-scale-factor=1",
             "--remote-debugging-port=0","--remote-debugging-address=127.0.0.1",
             f"--user-data-dir={prof}","about:blank"],
             stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,
             creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0))
        cdp=None
        try:
            port=wait_until(lambda:(prof/"DevToolsActivePort").read_text().splitlines()[0] if (prof/"DevToolsActivePort").exists() else None)
            pages=wait_until(lambda:json.loads(urlopen(f"http://127.0.0.1:{port}/json/list",timeout=1).read()))
            cdp=CDP(next(p["webSocketDebuggerUrl"] for p in pages if p["type"]=="page"))
            cdp.call("Page.enable")
            cdp.call("Runtime.enable")
            cdp.call("Emulation.setDeviceMetricsOverride",width=1440,height=1080,deviceScaleFactor=1,mobile=False)
            cdp.call("Page.navigate",url=html.resolve().as_uri())
            wait_until(lambda:cdp.evaluate("typeof selection!=='undefined' && selection.length>0"))
            cdp.evaluate("document.documentElement.style.scrollBehavior='auto';window.scrollTo(0,0)")
            init=cdp.evaluate("({n:selection.length,total:rows.length,width:document.documentElement.scrollWidth,client:document.documentElement.clientWidth,upgrades:document.querySelectorAll('#upgradeTable tbody tr').length})")
            assert init["n"]==count and init["total"]==count+stress and init["width"]<=init["client"] and init["upgrades"]>10,init
            def shot(name):
                time.sleep(.15)
                png=cdp.call("Page.captureScreenshot",format="png",fromSurface=True,captureBeyondViewport=False)["data"]
                (out/name).write_bytes(base64.b64decode(png))
                artifacts.append(name)
            shot("desktop-overview.png")
            cdp.evaluate("document.querySelector('#comparison').scrollIntoView()")
            shot("desktop-charts.png")
            assert cdp.evaluate("document.querySelectorAll('#incomeTimeline polyline').length===6 && selection.every(r=>r.timeline.at(-1)[1]===r.income_total)"), "ledger sample curves"
            cdp.evaluate("document.querySelector('#income-over-time').scrollIntoView()")
            shot("desktop-income-timeline.png")
            cdp.evaluate("document.querySelector('#incomeDeltaDetails').open=true;document.querySelector('#incomeDeltaDetails').scrollIntoView()")
            assert cdp.evaluate("document.querySelectorAll('#incomeDeltaTimeline polyline').length===3")
            shot("desktop-income-delta.png")
            cdp.evaluate("document.querySelector('#upgrades').scrollIntoView()")
            shot("desktop-upgrades.png")
            # Exercise page controls and combined filters (not only arithmetic).
            cdp.evaluate("document.querySelector('#next').click()")
            assert cdp.evaluate("page")==1
            cdp.evaluate("document.querySelector('#prev').click()")
            assert cdp.evaluate("page")==0
            cdp.evaluate("""(()=>{for(const [k,v] of Object.entries({profile:'A',players:'2',strategy:'automation',cohort:'N15',seed:'0',minActivity:'15',maxActivity:'15'})){const e=document.getElementById(k);e.value=v;e.dispatchEvent(new Event('input',{bubbles:true}));}})()""")
            filtered=cdp.evaluate("selection.map(r=>r.id)")
            assert filtered==["A-N15-P2-automation-S000"],filtered
            cdp.evaluate("document.querySelector('#runTable [data-id]').click()")
            detail=cdp.evaluate("({id:chosen.id,cmd:document.querySelector('#replayText').textContent,hash:document.querySelector('#detailBody code').textContent})")
            assert detail["id"]==filtered[0] and "--seed 0" in detail["cmd"] and "--activity 0.15" in detail["cmd"] and len(detail["hash"])>=71,detail
            shot("desktop-replay.png")
            assert cdp.evaluate("document.querySelectorAll('#detailBody .line-plot polyline').length===3")
            cdp.evaluate("document.querySelector('#detailBody .line-plot').scrollIntoView()")
            shot("desktop-replay-timeline.png")
            cdp.call("Browser.setDownloadBehavior",behavior="allow",downloadPath=str(dl))
            cdp.evaluate("document.querySelector('#export').click()")
            downloaded=dl/"E193-Auswahl.csv"
            wait_until(lambda:downloaded.is_file() and downloaded.stat().st_size>100)
            with downloaded.open(encoding="utf-8-sig",newline="") as stream:
                exported=list(csv.DictReader(stream))
            assert len(exported)==1 and exported[0]["id"]==filtered[0] and exported[0]["replay_command"]==detail["cmd"],exported
            assert len(json.loads(exported[0]["sampled_ledger_json"]))==16
            cdp.evaluate("document.querySelector('#reset').click();document.querySelector('#cohort').value='stress';document.querySelector('#cohort').dispatchEvent(new Event('input'));document.querySelector('#outcome').value='stalled';document.querySelector('#outcome').dispatchEvent(new Event('input'))")
            assert cdp.evaluate("selection.length=== "+str(stress)+" && selection.every(r=>r.first_paid_s===null&&r.end_reason.startsWith('stalled'))"), "stress cohort"
            cdp.evaluate("document.querySelector('#seed').value='99999';document.querySelector('#seed').dispatchEvent(new Event('input'))")
            assert cdp.evaluate("selection.length===0 && document.querySelector('#export').disabled")
            cdp.evaluate("document.querySelector('#reset').click();window.scrollTo(0,0)")
            cdp.call("Emulation.setDeviceMetricsOverride",width=390,height=844,deviceScaleFactor=1,mobile=True)
            wait_until(lambda: cdp.evaluate("document.documentElement.clientWidth===390"))
            mobile=cdp.evaluate("({width:document.documentElement.scrollWidth,client:document.documentElement.clientWidth})")
            assert mobile["width"]<=mobile["client"],mobile
            shot("mobile-overview.png")
            cdp.evaluate("document.querySelector('#comparison').scrollIntoView()")
            shot("mobile-charts.png")
            result=dict(normal=count,stress=stress,desktop=init,mobile=mobile,filter=filtered,detail=detail,
                        filtered_csv_rows=len(exported),proof=artifacts,all_checks="pass")
            (out/"browser-smoke.json").write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding="utf-8",newline="\n")
            print(json.dumps(result,ensure_ascii=True,indent=2))
        finally:
            if cdp:
                try:cdp.call("Browser.close")
                except (RuntimeError,EOFError,OSError):pass
                cdp.close()
            try:proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait(timeout=30)


if __name__=="__main__":
    p=argparse.ArgumentParser(__doc__)
    p.add_argument("--chrome",type=Path,required=True)
    p.add_argument("--report",type=Path,default=DEFAULT)
    p.add_argument("--out",type=Path,default=HERE/"out"/"e193"/"proof")
    args=p.parse_args()
    smoke(args.chrome,args.report,args.out)
