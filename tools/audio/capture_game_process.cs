// Process-only WASAPI review capture, from public API contracts in Microsoft Learn:
// Application loopback audio capture; AUDIOCLIENT_ACTIVATION_PARAMS;
// ActivateAudioInterfaceAsync. Original C# interop, no copied C++ sample.
// No endpoint-wide loopback, microphone, volume or mute changes.
using System;
using System.IO;
using System.Threading;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
namespace EisplanetReviewAudio {
    [ComImport, Guid("72A22D78-CDE4-431D-B8CC-843A71199B6D"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IActivation {
        [PreserveSig] int GetActivateResult(out int activationResult, [MarshalAs(UnmanagedType.IUnknown)] out object result);
    }
    [ComImport, Guid("41D949AB-9862-444A-80F6-C261334DA5EB"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface ICompletion {
        [PreserveSig] int ActivateCompleted(IActivation operation);
    }
    [ComImport, Guid("94EA2B94-E9CC-49E0-C0FF-EE64CA8F5B90"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IAgile {}
    [ComImport, Guid("1CB9AD4C-DBFA-4C32-B178-C2F568A703B2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface IAudioClient {
        [PreserveSig] int Initialize(int mode, uint flags, long duration, long periodicity, ref WaveFormat format, IntPtr session);
        [PreserveSig] int GetBufferSize(out uint frames);
        [PreserveSig] int GetStreamLatency(out long latency);
        [PreserveSig] int GetCurrentPadding(out uint frames);
        [PreserveSig] int IsFormatSupported(int mode, IntPtr format, out IntPtr closest);
        [PreserveSig] int GetMixFormat(out IntPtr format);
        [PreserveSig] int GetDevicePeriod(out long defaultPeriod, out long minimum);
        [PreserveSig] int Start();
        [PreserveSig] int Stop();
        [PreserveSig] int Reset();
        [PreserveSig] int SetEventHandle(IntPtr handle);
        [PreserveSig] int GetService(ref Guid iid, [MarshalAs(UnmanagedType.IUnknown)] out object result);
    }
    [ComImport, Guid("C8ADBD64-E71E-48A0-A4DE-185C395CD317"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface ICapture {
        [PreserveSig] int GetBuffer(out IntPtr data, out uint frames, out uint flags, out ulong devicePosition, out ulong qpcPosition);
        [PreserveSig] int ReleaseBuffer(uint frames);
        [PreserveSig] int GetNextPacketSize(out uint frames);
    }
    [StructLayout(LayoutKind.Sequential, Pack=2)]
    public struct WaveFormat {
        public ushort tag, channels;
        public uint samples, bytesPerSecond;
        public ushort align, bits, extra;
    }
    [ComVisible(true), ClassInterface(ClassInterfaceType.None)]
    public sealed class Completion : ICompletion, IAgile {
        public readonly ManualResetEvent Ready = new ManualResetEvent(false);
        public IAudioClient Client;
        public Exception Failure;
        public int ActivateCompleted(IActivation op) {
            try {
                int hr; object obj;
                Capture.Check(op.GetActivateResult(out hr,out obj)); Capture.Check(hr);
                Client=(IAudioClient)obj;
            } catch(Exception e) { Failure=e; }
            finally { Ready.Set(); }
            return 0;
        }
    }
    public static class Capture {
        [DllImport("Mmdevapi.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
        static extern int ActivateAudioInterfaceAsync(
            [MarshalAs(UnmanagedType.LPWStr)] string device,
            ref Guid iid, IntPtr activationParams,
            [MarshalAs(UnmanagedType.Interface)] ICompletion callback,
            out IActivation operation);
        public static void Check(int hr) { if(hr<0) Marshal.ThrowExceptionForHR(hr); }
        static void Four(BinaryWriter w, string id) { w.Write(Encoding.ASCII.GetBytes(id)); }
        public static void Record(int pid, string expectedExe, string path, int seconds) {
            Exception failure=null;
            Thread t=new Thread(()=> {try { Run(pid,expectedExe,path,seconds); } catch(Exception e){failure=e;}});
            t.SetApartmentState(ApartmentState.MTA);
            t.Start(); t.Join();
            if(failure!=null) throw new InvalidOperationException("Process-specific capture failed",failure);
        }
        static void Run(int pid, string expectedExe, string path, int seconds) {
            using(var target=Process.GetProcessById(pid))
            using(var sampleReady=new AutoResetEvent(false)) {
                if(!string.Equals(target.MainModule.FileName,expectedExe,StringComparison.OrdinalIgnoreCase)) throw new InvalidOperationException("Target PID changed" );
                var pinned=target.Handle; // hold exact process identity
                if(IntPtr.Size!=8) throw new NotSupportedException("64-bit PowerShell required");
                IntPtr activation=Marshal.AllocCoTaskMem(12);
                IntPtr variant=Marshal.AllocCoTaskMem(24);
                var callback=new Completion();
                IActivation operation=null;
                IAudioClient client=null;
                ICapture capture=null;
                bool started=false;
                try {
                    Marshal.Copy(new byte[24],0,variant,24);
                    Marshal.WriteInt32(activation,0,1); // process loopback activation
                    Marshal.WriteInt32(activation,4,pid);
                    Marshal.WriteInt32(activation,8,0); // include target process tree ONLY
                    Marshal.WriteInt16(variant,0,65); // PROPVARIANT VT_BLOB
                    Marshal.WriteInt32(variant,8,12);
                    Marshal.WriteIntPtr(variant,16,activation);
                    Guid iid=typeof(IAudioClient).GUID;
                    Check(ActivateAudioInterfaceAsync("VAD\\Process_Loopback",ref iid,variant,callback,out operation));
                    if(!callback.Ready.WaitOne(9000)) throw new TimeoutException("Timed out activating exact PID stream");
                    if(callback.Failure!=null) throw callback.Failure;
                    client=callback.Client;
                    var fmt=new WaveFormat{ tag=1,channels=2,samples=44100,bytesPerSecond=176400,align=4,bits=16,extra=0 };
                    Check(client.Initialize(0,0x80060000u,0,0,ref fmt,IntPtr.Zero));
                    Check(client.SetEventHandle(sampleReady.SafeWaitHandle.DangerousGetHandle()));
                    Guid captureId=typeof(ICapture).GUID;
                    object obj; Check(client.GetService(ref captureId,out obj)); capture=(ICapture)obj;
                    if(target.HasExited) throw new InvalidOperationException("Review process exited before capture");
                    using(var file=new FileStream(path,FileMode.CreateNew,FileAccess.Write,FileShare.Read))
                    using(var w=new BinaryWriter(file)) {
                        Four(w,"RIFF"); w.Write(0u); Four(w,"WAVE"); Four(w,"fmt "); w.Write(16u);
                        w.Write(fmt.tag); w.Write(fmt.channels); w.Write(fmt.samples); w.Write(fmt.bytesPerSecond);
                        w.Write(fmt.align); w.Write(fmt.bits); Four(w,"data"); w.Write(0u);
                        long frames=0,nonsilent=0,discontinuities=0,peak=0; double squares=0;
                        Check(client.Start()); started=true;
                        Console.WriteLine("GAME_CAPTURE START pid={0} utc={1:o} format=44100x2x16",pid,DateTimeOffset.UtcNow);
                        var clock=Stopwatch.StartNew();
                        while(clock.Elapsed.TotalSeconds<seconds && !target.HasExited) {
                            sampleReady.WaitOne(35);
                            uint count; Check(capture.GetNextPacketSize(out count));
                            while(count!=0) {
                                IntPtr ptr; uint packet,flags; ulong pos,qpc;
                                Check(capture.GetBuffer(out ptr,out packet,out flags,out pos,out qpc));
                                try {
                                    var buf=new byte[checked((int)packet*4)];
                                    if((flags&2)==0 && ptr!=IntPtr.Zero) Marshal.Copy(ptr,buf,0,buf.Length);
                                    for(int i=0;i<buf.Length;i+=2){
                                        int value=(short)(buf[i] | buf[i+1]<<8);
                                        peak=Math.Max(peak,Math.Abs(value));
                                        squares+=(double)value*value;
                                        if(value!=0) nonsilent++;
                                    }
                                    if((flags&1)!=0) discontinuities++;
                                    w.Write(buf); frames+=packet;
                                } finally {Check(capture.ReleaseBuffer(packet));}
                                Check(capture.GetNextPacketSize(out count));
                            }
                        }
                        Check(client.Stop()); started=false;
                        long bytes=frames*4;
                        if(bytes>uint.MaxValue-36) throw new OverflowException("WAV length");
                        file.Position=4; w.Write((uint)(bytes+36)); file.Position=40; w.Write((uint)bytes);
                        w.Flush();
                        double rms=frames>0?Math.Sqrt(squares/(frames*2))/32768.0:0;
                        Console.WriteLine("GAME_CAPTURE END pid={0} utc={1:o} frames={2} seconds={3:F3} nonsilent_samples={4} peak={5:F8} rms={6:F8} discontinuities={7}",
                            pid,DateTimeOffset.UtcNow,frames,frames/44100.0,nonsilent,peak/32768.0,rms,discontinuities);
                        if(frames==0) throw new InvalidOperationException("No captured frames");
                    }
                } finally {
                    if(started && client!=null) client.Stop();
                    if(capture!=null) Marshal.ReleaseComObject(capture);
                    if(client!=null) Marshal.ReleaseComObject(client);
                    if(operation!=null) Marshal.ReleaseComObject(operation);
                    Marshal.FreeCoTaskMem(variant); Marshal.FreeCoTaskMem(activation);
                    GC.KeepAlive(callback);
                }
            }
        }
    }
}
