import csv
import tempfile
import unittest
from pathlib import Path

from analyze import frame_stats, native_frames, native_snow, percentile, presentmon, telemetry, render_spans


class BenchmarkTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.p = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def write_frames(self, durations, phases=None, widths=None, modes=None):
        p = self.p / 'frames.csv'
        elapsed = 0
        with p.open('w', newline='') as f:
            writer = csv.writer(f)
            writer.writerow('frame,elapsed_ns,app_gap_ns,phase,width,height,focused,present_mode'.split(','))
            for i, duration in enumerate(durations):
                delta = int(duration * 1e6)
                elapsed += delta
                writer.writerow([i+2, elapsed, delta, phases[i] if phases else 'play',
                                 widths[i] if widths else 1280, 720, 'true', modes[i] if modes else 'Fifo'])
        return p

    def test_pacing_stats_retain_stalls(self):
        m = frame_stats([10] * 98 + [50, 100])
        self.assertEqual(m['frame_ms_p50'], 10)
        self.assertEqual(m['frame_ms_p95'], 10)
        self.assertEqual(m['frame_ms_p99'], 50)
        self.assertEqual(m['fps_1pct_low'], 10)
        self.assertEqual(m['over_33_33ms'], 2)
        self.assertEqual(m['over_100ms'], 0)
        self.assertAlmostEqual(m['fps_mean'], 100000 / 1130)

    def test_warmup_and_loading_do_not_pollute_play(self):
        p = self.write_frames([2000, 500, 300, 10, 10, 10, 120], ['loading', 'loading'] + ['play'] * 5)
        m = native_frames(p, warmup=.020)['metrics']
        self.assertEqual(m['frames'], 2)
        self.assertEqual(m['frame_ms_max'], 120)

    def test_mixed_resolution_not_combined(self):
        p = self.write_frames([16]*6, widths=[1280]*3+[960]*3)
        with self.assertRaisesRegex(ValueError, 'mixed'):
            native_frames(p, warmup=0)
        self.assertEqual(native_frames(p, warmup=0, width=1280)['metrics']['frames'], 2)

    def test_no_play_fails_truthfully(self):
        p = self.write_frames([10, 20], phases=['menu', 'loading'])
        self.assertIsNone(native_frames(p, warmup=0)['metrics'])

    def test_reject_gap_inconsistency(self):
        p = self.write_frames([10,10])
        p.write_text(p.read_text().replace('3,20000000,10000000', '3,20000001,10000000'))
        with self.assertRaisesRegex(ValueError, 'disagree'):
            native_frames(p, warmup=0)

    def test_time_range_preserves_long_stalls(self):
        p = self.write_frames([10,10,200,10])
        m = native_frames(p, warmup=0, start=.020, end=.220)['metrics']
        self.assertEqual(m['frames'], 1)
        self.assertEqual(m['frame_ms_max'], 200)

    def test_native_snow_separates_idle_and_admitted(self):
        p = self.p/'native.log'
        p.write_text('INFO E343_SNOW_STAGE lane=paired_adopt tick=7 attempts=0 whole_us=100 selection_us=50 build_us=0 publication_cpu_us=0 permit_us=0\n'
                     'INFO E343_SNOW_STAGE lane=paired_adopt tick=8 attempts=1 whole_us=25000 selection_us=2000 build_us=18000 publication_cpu_us=5000 permit_us=0\n'
                     'INFO E343_SNOW_STAGE lane=paired_adopt tick=9 attempts=2 whole_us=45000 selection_us=3000 build_us=40000 publication_cpu_us=2000 permit_us=0\n')
        m = native_snow(p)['lanes']['paired_adopt']
        self.assertEqual(m['attempts'], 3)
        self.assertEqual(m['sampled_idle_frames'], 1)
        self.assertEqual(m['build_ms_p95'], 40)
        self.assertEqual(m['publication_cpu_ms_max'], 5)

    def test_missing_gpu_not_zero(self):
        p = self.p/'telemetry.csv'
        p.write_text('process_cpu_pct_machine,gpu_global_pct,gpu_process_dedicated_mib\n10,80,\n20,90,N/A\n')
        m = telemetry(p)
        self.assertEqual(m['process_cpu_pct_machine']['p95'], 20)
        self.assertIsNone(m['gpu_process_dedicated_mib'])

    def test_presentmon_filter_process_and_swapchain(self):
        p = self.p/'p.csv'
        p.write_text('ProcessID,SwapChainAddress,MsBetweenPresents,GPUTime\n9,a,8,2\n9,b,99,5\n8,a,123,40\n')
        with self.assertRaisesRegex(ValueError, 'swapchain'):
            presentmon(p, 9)
        r = presentmon(p, 9, 'a')
        self.assertEqual(r['MsBetweenPresents']['frame_ms_p95'], 8)
        self.assertEqual(r['GPUTime']['ms_p95'], 2)
        self.assertNotIn('fps_mean',r['GPUTime'])

    def test_render_timestamp_presence_and_no_inferred_gpu(self):
        p = self.p/'render.csv'
        p.write_text('read_frame,elapsed_ns,path,span_ms\n1,100,render/main/elapsed_cpu,3\n')
        self.assertEqual(render_spans(p)['gpu_timing'], 'unavailable_or_unobserved_no_gpu_time')
        with p.open('a') as f:
            f.write('2,200,render/main/elapsed_gpu,5\n3,300,render/main/elapsed_gpu,10\n')
        r = render_spans(p)
        self.assertEqual(r['gpu_timing'], 'actual_timestamp_samples')
        self.assertEqual(r['spans']['render/main/elapsed_gpu']['ms_p95'], 10)
        self.assertNotIn('gpu_total_ms',r)

    def test_reject_nonfinite_and_nonpositive(self):
        for x in (0,-1,float('nan'),float('inf')):
            with self.assertRaises(ValueError):
                frame_stats([x])
        self.assertEqual(percentile([3,1,2], .99),3)


if __name__ == '__main__':
    unittest.main()

