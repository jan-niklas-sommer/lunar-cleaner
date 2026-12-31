#!/usr/bin/env python3
"""Bounded streaming CPU summary of the tracing-chrome 0.7.2 line-array format.

Only the actual compact line-array writer is supported. No exclusive time,
GPU timing, display FPS, or inferred causal chains.
"""
import argparse
from array import array
from collections import Counter
import csv
import hashlib
import json
import math
from pathlib import Path
import re

from analyze import digest
from trace_analyze import FRAME_RE, PULSE_RE, STAGES, ident

MAX_LINE = 1024*1024
MAX_NAMES = 8192
MAX_NAME_CHARS = 4096
MAX_LANES = 256
MAX_DEPTH = 256
MAX_ACTIVE = 4096
MAX_FRAMES = 65536
MAX_WITNESSES = 128
MAX_NS = 2**53-1


def require(ok, why):
    if not ok:
        raise ValueError(why)


def invalid_json(_):
    raise ValueError("nonfinite JSON value")


def events(path, checksum, max_bytes):
    """Actual tracing-chrome writer uses [\n, comma/newline, and final \n].
    Bounded readline rejects arbitrary multiline/oversized events, trailing data,
    missing comma, trailing comma, and missing closing delimiter."""
    require(path.stat().st_size <= max_bytes,"trace exceeds explicit disk/read cap")
    total=0
    with path.open("rb") as f:
        def line():
            nonlocal total
            v=f.readline(MAX_LINE+1)
            require(len(v)<=MAX_LINE,"oversized Chrome record")
            total+=len(v)
            require(total<=max_bytes,"trace grew beyond explicit cap")
            checksum.update(v)
            return v
        require(line().strip()==b"[","expected tracing-chrome line-array header")
        state="first"
        while True:
            raw=line()
            require(bool(raw),"truncated Chrome trace, missing closing bracket")
            row=raw.strip()
            if not row:
                continue
            if row==b"]":
                require(state!="comma","trailing comma")
                while True:
                    tail=line()
                    if not tail:return
                    require(not tail.strip(),"trailing data after trace")
            require(state!="last","missing comma between Chrome records")
            comma=row.endswith(b",")
            event=json.loads(row[:-1] if comma else row,parse_constant=invalid_json)
            require(isinstance(event,dict),"nonobject Chrome event")
            yield event
            state="comma" if comma else "last"


def nanos(value):
    # tracing-chrome get_ts is elapsed.as_nanos() as f64 / 1000.0.
    # Its emitted clock can be recovered to nearest nanosecond on this bound.
    require(type(value) in (int,float) and math.isfinite(value) and
            0<=value<=MAX_NS/1000,"invalid/overlarge Chrome timestamp")
    n=round(value*1000)
    require(0<=n<=MAX_NS,"invalid timestamp conversion")
    return n


class Stats:
    __slots__=("count","total","max","hist")
    def __init__(self):
        self.count=self.total=self.max=0
        self.hist=array("Q",[0])*54

    def add(self,n):
        self.count+=1
        self.total+=n
        self.max=max(self.max,n)
        self.hist[n.bit_length()]+=1

    def bound(self, percent):
        needed=(self.count*percent+99)//100
        seen=0
        for b,count in enumerate(self.hist):
            seen+=count
            if seen>=needed:
                return [0,0] if not b else [2**(b-1),min(self.max,2**b-1)]
        raise ValueError("invalid histogram")

    def report(self):
        return dict(count=self.count,total_ns=self.total,max_ns=self.max,
                    p50_ns_bin=self.bound(50),p95_ns_bin=self.bound(95),p99_ns_bin=self.bound(99))


def native_rows(path):
    if path is None:return {}
    out={};prior=None
    with path.open(newline="",encoding="utf-8-sig") as f:
        for r in csv.DictReader(f):
            i,elapsed,gap=(int(r[k]) for k in ("frame","elapsed_ns","app_gap_ns"))
            require(i>0 and 0<gap<=elapsed and r["phase"] in ("play","loading","menu","fatal")
                    and (prior is None or i>prior[0] and elapsed>prior[1]),"invalid CSV frame row")
            require(len(out)<MAX_FRAMES,"native CSV row cap exceeded")
            out[i]=(elapsed,gap,r["phase"])
            prior=(i,elapsed)
    require(out,"empty native CSV")
    return out


class Streaming:
    def __init__(self, rows):
        self.rows=rows
        self.stats={}
        self.counts=Counter()
        self.lanes={}
        self.names={}
        self.last={}
        self.active=0
        self.frame_ids=set()
        self.frame_pid=None
        self.frame_common=0
        self.frame_examples=[]
        self.pulse_stages=Counter()
        self.pulse_examples=[]
        self.pulse_pid=None

    def lane(self,pid,tid):
        require(ident(pid) and ident(tid) and all(not isinstance(v,str) or len(v)<=MAX_NAME_CHARS for v in (pid,tid)),"invalid pid/tid")
        k=(pid,tid)
        if k not in self.lanes:
            require(len(self.lanes)<MAX_LANES,"trace lane cap exceeded")
            self.lanes[k]=[]
        return k

    def consume(self,e):
        self.counts["events"]+=1
        ph=e.get("ph")
        require(isinstance(ph,str),"missing Chrome phase")
        if ph=="M":
            self.counts["metadata"]+=1
            if e.get("name")=="thread_name":
                k=self.lane(e.get("pid"),e.get("tid"))
                name=e.get("args",{}).get("name")
                require(isinstance(name,str) and len(name)<=MAX_NAME_CHARS,"invalid thread name")
                require(k not in self.names or self.names[k]==name,"conflicting thread name")
                self.names[k]=name
            return
        if ph not in ("X","B","E"):
            self.counts["ignored_non_sync_events"]+=1
            return
        k=self.lane(e.get("pid"),e.get("tid"))
        ts=nanos(e.get("ts"))
        require(ts>=self.last.get(k,0),"per-thread timestamp reverses; streaming requires original ordered emitter")
        self.last[k]=ts
        stack=self.lanes[k]
        name=e.get("name")
        args=e.get("args",{})
        cat=e.get("cat","")
        require(isinstance(args,dict) and isinstance(cat,str) and len(cat)<=MAX_NAME_CHARS,"invalid event metadata")
        if ph=="E":
            require(stack,"unmatched end")
            start,bname,bcat,bmarker=stack.pop()
            self.active-=1
            require(name in (None,"",bname),"mismatched end")
            self.record(k,start,ts,bname,bcat,bmarker)
            return
        require(isinstance(name,str) and 0<len(name)<=MAX_NAME_CHARS,"invalid or overlong span name")
        marker=self.marker(name,args)
        if ph=="B":
            require(len(stack)<MAX_DEPTH and self.active<MAX_ACTIVE,"active stack bound exceeded")
            stack.append((ts,name,cat,marker))
            self.active+=1
        else:
            end=ts+nanos(e.get("dur"))
            require(end<=MAX_NS,"X span out of bounds")
            self.record(k,ts,end,name,cat,marker)

    def marker(self,name,args):
        if name.startswith("forest_perf_frame"):
            m=FRAME_RE.fullmatch(name)
            if m:
                f,e,d,p=int(m[1]),int(m[2]),int(m[3]),m[4]
            else:
                require(name=="forest_perf_frame","malformed frame marker name")
                f,e,d,p=(args.get(k) for k in ("frame_id","elapsed_ns","app_gap_ns","phase"))
            require(all(type(x)==int and x>0 for x in (f,e,d)) and d<=e and
                    p in ("play","loading","menu","fatal"),"malformed frame marker")
            return ("frame",f,e,d,p)
        if name.startswith("forest_perf_pulse"):
            m=PULSE_RE.fullmatch(name)
            if m:
                require(m[4] is not None,"pulse marker lacks actual job/frontier")
                p,f,stage,j,front,known=int(m[1]),int(m[2]),m[3],int(m[4]),int(m[5]),m[6]=="true"
            else:
                require(name=="forest_perf_pulse","malformed pulse marker name")
                p,f,stage,j,front,known=(args.get(k) for k in
                    ("pulse_id","frame_id","stage","job_id","frontier","frontier_known"))
            require(type(p)==int and p>0 and type(f)==int and f>0 and stage in STAGES and
                    type(j)==int and j>=0 and type(front)==int and front>=0 and type(known)==bool and
                    (j>0)==known and (known or front==0),"malformed actual pulse marker")
            return ("pulse",p,f,stage,j,front,known)
        return None

    def record(self,k,start,end,name,cat,marker):
        require(end>=start,"negative complete span")
        self.counts["complete_spans"]+=1
        if marker is not None:
            if marker[0]=="frame":
                _,f,elapsed,gap,phase=marker
                require(len(self.frame_ids)<MAX_FRAMES and f not in self.frame_ids,"frame marker duplicate or bound")
                require(self.frame_pid is None or self.frame_pid==k[0],"multiple frame-marker processes")
                self.frame_pid=k[0];self.frame_ids.add(f)
                if f in self.rows:
                    require(self.rows[f]==(elapsed,gap,phase),"frame marker and CSV clocks disagree")
                    self.frame_common+=1
                if len(self.frame_examples)<MAX_WITNESSES:
                    self.frame_examples.append(dict(frame_id=f,elapsed_ns=elapsed,gap_ns=gap,phase=phase,trace_ns=start,tid=k[1]))
                name="forest_perf_frame"
            else:
                _,p,f,stage,j,front,known=marker
                require(self.pulse_pid is None or self.pulse_pid==k[0],"multiple pulse-marker processes")
                self.pulse_pid=k[0]
                self.pulse_stages[stage]+=1
                if len(self.pulse_examples)<MAX_WITNESSES:
                    self.pulse_examples.append(dict(pulse_id=p,frame_id=f,stage=stage,job_id=j,frontier=front,
                                            frontier_known=known,trace_ns=start,tid=k[1]))
                name="forest_perf_pulse:"+stage
        key=(cat,name)
        if key not in self.stats:
            require(len(self.stats)<MAX_NAMES,"span-name cardinality cap exceeded")
            self.stats[key]=Stats()
        self.stats[key].add(end-start)

    def report(self,allow_open_tail=False):
        if self.active:
            require(allow_open_tail,"unmatched begin at file end")
        self.counts["unmatched_begin_at_complete_file_end"]=self.active
        open_tail=[dict(pid=k[0],tid=k[1],name=name,category=cat,start_ns=start)
                   for k,stack in self.lanes.items() for start,name,cat,_ in stack]
        require(self.counts["complete_spans"]>0,"no synchronous spans")
        if self.rows:
            require(self.frame_common>0,"no matching actual frame markers")
        require(self.pulse_pid is None or self.frame_pid is None or self.pulse_pid==self.frame_pid,
                "frame and pulse marker processes disagree")
        results=[dict(category=k[0],name=k[1],**v.report()) for k,v in self.stats.items()]
        results.sort(key=lambda r:r["total_ns"],reverse=True)
        return dict(counts=dict(self.counts),lanes=len(self.lanes),
                    integrity="complete_json_open_spans_omitted" if self.active else "complete_synchronous_pairs",
                    unmatched_open_tail=open_tail,
                    thread_names=[dict(pid=k[0],tid=k[1],name=v) for k,v in self.names.items()],
                    inclusive_spans=results,
                    frame_markers=dict(count=len(self.frame_ids),exact_csv_matches=self.frame_common,
                        marker_only=len(self.frame_ids)-self.frame_common,csv_only=len(self.rows)-self.frame_common,
                        sample_first=self.frame_examples),
                    pulse_markers=dict(count_by_stage=dict(self.pulse_stages),sample_first=self.pulse_examples,
                        causal_pairs="unavailable_in_streaming_summary"))


def summarize(trace,frames,max_bytes,allow_open_tail=False):
    state=Streaming(native_rows(frames));sha=hashlib.sha256()
    for e in events(trace,sha,max_bytes):
        state.consume(e)
    return dict(trace_sha256=sha.hexdigest(),
                scope="exact per-category/name inclusive counts and summed/max durations after nanosecond rounding of actual Chrome timestamps; dynamic frame/pulse names grouped by actual marker kind/stage; power-of-two histogram quantile bounds only; no exclusive time, causal pairs, CPU cycles, GPU or display FPS",
                **state.report(allow_open_tail))


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--trace",type=Path,required=True)
    p.add_argument("--frames",type=Path)
    p.add_argument("--output",type=Path,required=True)
    p.add_argument("--max-mib",type=int,required=True,help="explicit bounded maximum; 1..4096 MiB")
    p.add_argument("--allow-open-tail",action="store_true",help="explicit partial diagnostic; complete JSON, omit unmatched final B spans only")
    p.add_argument("--exe",type=Path,required=True)
    p.add_argument("--asset-manifest",type=Path,required=True)
    p.add_argument("--commit",required=True)
    p.add_argument("--scenario",required=True)
    a=p.parse_args()
    require(1<=a.max_mib<=4096 and re.fullmatch(r"[a-f0-9]{40}",a.commit),"invalid explicit cap or commit")
    require(not a.output.exists(),"output already exists")
    report=summarize(a.trace,a.frames,a.max_mib*1024*1024,a.allow_open_tail)
    report["metadata"]=dict(commit=a.commit,scenario=a.scenario,exe_sha256=digest(a.exe),
                            asset_manifest_sha256=digest(a.asset_manifest))
    with a.output.open("x",encoding="utf-8") as f:
        json.dump(report,f,indent=2,allow_nan=False);f.write("\n")
    print("streaming CPU interval summary only",report["integrity"],report["counts"])
    return 2 if report["unmatched_open_tail"] else 0


if __name__=="__main__":
    try: raise SystemExit(main())
    except (OSError,ValueError,TypeError,KeyError,OverflowError) as e:
        raise SystemExit(f"Streaming trace refused: {e}")
