import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from trace_stream import summarize


def actual_lines(events):
    return "[\n"+",\n".join(json.dumps(x,separators=(",",":")) for x in events)+"\n]"


def event(ph, ts, name=None, tid=1, **rest):
    out=dict(ph=ph,ts=ts,pid=1,tid=tid,**rest)
    if name is not None:out["name"]=name
    return out


class StreamingTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.path=Path(self.temp.name)/"trace.json"
        self.frames=Path(self.temp.name)/"frames.csv"

    def tearDown(self):
        self.temp.cleanup()

    def run_events(self,events,frames=None):
        data=actual_lines(events).encode()
        self.path.write_bytes(data)
        out=summarize(self.path,frames,1024*1024)
        self.assertEqual(out["trace_sha256"],hashlib.sha256(data).hexdigest())
        return out

    def test_exact_totals_max_counts_and_binned_quantiles(self):
        rows=[event("B",0,"parent"),event("B",.001,"child"),event("B",.001,"parallel",tid=2),
              event("E",.003,"child"),event("E",.007,"parallel",tid=2),event("E",.008,"parent"),
              event("X",.010,"child",dur=.005)]
        out=self.run_events(rows)
        by={x["name"]:x for x in out["inclusive_spans"]}
        self.assertEqual(by["child"]["count"],2)
        self.assertEqual(by["child"]["total_ns"],7)
        self.assertEqual(by["child"]["max_ns"],5)
        self.assertEqual(by["child"]["p99_ns_bin"],[4,5])
        self.assertEqual(by["parent"]["total_ns"],8)
        self.assertEqual(by["parallel"]["total_ns"],6)
        self.assertEqual(out["counts"]["complete_spans"],4)
        self.assertEqual(out["lanes"],2)

    def test_actual_markers_preserved_and_no_fake_pairs(self):
        self.frames.write_text("frame,elapsed_ns,app_gap_ns,phase,width,height,focused,present_mode\n2,2000,1000,play,960,540,true,AutoVsync\n")
        rows=[event("B",1,'forest_perf_frame: frame_id=2 elapsed_ns=2000 app_gap_ns=1000 phase="play"'),
              event("E",1.002),
              event("X",2,'forest_perf_pulse: pulse_id=12 frame_id=2 stage="worker_begin" job_id=7 frontier=99 frontier_known=true',dur=0)]
        out=self.run_events(rows,self.frames)
        self.assertEqual(out["frame_markers"]["exact_csv_matches"],1)
        self.assertEqual(out["pulse_markers"]["count_by_stage"],{"worker_begin":1})
        self.assertEqual(out["pulse_markers"]["sample_first"][0]["frontier"],99)
        self.assertEqual(out["pulse_markers"]["causal_pairs"],"unavailable_in_streaming_summary")
        rows[0]["name"]=rows[0]["name"].replace("2000","3000")
        self.path.write_text(actual_lines(rows))
        with self.assertRaises(ValueError):summarize(self.path,self.frames,1024*1024)

    def test_reject_incomplete_and_invalid_streams(self):
        for text in ("[\n"+json.dumps(event("X",1,"a",dur=2)),"[\n{},\n]", "[\n{}\n{}\n]",
                     "[\nNaN\n]", "[\n"+json.dumps(event("X",0,"a",dur=1))+"\n]\nextra"):
            self.path.write_text(text)
            with self.assertRaises(ValueError):summarize(self.path,None,1024*1024)
        for rows in ([event("B",1,"a")],[event("E",1,"a")],
                     [event("B",1,"a"),event("E",2,"b")],
                     [event("B",2,"a"),event("E",1,"a")]):
            self.path.write_text(actual_lines(rows))
            with self.assertRaises(ValueError):summarize(self.path,None,1024*1024)

    def test_explicit_partial_open_tail_never_reconstructs_span(self):
        rows=[event("B",1,"runner"),event("B",2,"child"),event("E",3,"child")]
        self.path.write_text(actual_lines(rows))
        with self.assertRaises(ValueError):summarize(self.path,None,1024*1024)
        report=summarize(self.path,None,1024*1024,allow_open_tail=True)
        self.assertEqual(report["integrity"],"complete_json_open_spans_omitted")
        self.assertEqual(report["unmatched_open_tail"][0]["name"],"runner")
        self.assertEqual([x["name"] for x in report["inclusive_spans"]],["child"])
        self.path.write_text(actual_lines(rows)[:-1])
        with self.assertRaises(ValueError):summarize(self.path,None,1024*1024,allow_open_tail=True)

    def test_bounds_and_actual_writer_layout(self):
        self.path.write_text(actual_lines([event("X",1,"a",dur=1),event("X",2,"b",dur=1)]))
        with self.assertRaises(ValueError):summarize(self.path,None,10)
        with patch("trace_stream.MAX_NAMES",1):
            with self.assertRaises(ValueError):summarize(self.path,None,1024*1024)
        with patch("trace_stream.MAX_LINE",8):
            with self.assertRaises(ValueError):summarize(self.path,None,1024*1024)
        self.path.write_text('[{"ph":"X","ts":1,"dur":1,"name":"x","pid":1,"tid":1}]')
        with self.assertRaises(ValueError):summarize(self.path,None,1024*1024)


if __name__=="__main__":
    unittest.main()
