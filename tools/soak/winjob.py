"""Windows-only bounded process tree. Never joins or terminates outside PIDs.
The child starts suspended, enters a new anonymous kill-on-close Job, then
resumes; the trusted existing PowerShell runner and descendants inherit it.
No global input, no network configuration, no system/environment mutation.
"""
from __future__ import annotations
import ctypes as C
from ctypes import wintypes as W
import os
import subprocess
import time

D = W.DWORD
H = W.HANDLE
P = C.c_void_p
S = C.c_size_t
Q = C.c_uint64
B = W.BOOL

class Io(C.Structure):
    _fields_ = [(name, Q) for name in ('read_ops','write_ops','other_ops','read_bytes','write_bytes','other_bytes')]

class Basic(C.Structure):
    _fields_ = [('process_time',C.c_int64),('job_time',C.c_int64),('flags',D),('min_working_set',S),('max_working_set',S),('active_limit',D),('affinity',S),('priority',D),('scheduling',D)]

class Limits(C.Structure):
    _fields_ = [('basic',Basic),('io',Io),('process_mem',S),('job_mem',S),('peak_process',S),('peak_job',S)]

class Startup(C.Structure):
    _fields_ = [('cb',D),('reserved',W.LPWSTR),('desktop',W.LPWSTR),('title',W.LPWSTR),('x',D),('y',D),('xsize',D),('ysize',D),('xcount',D),('ycount',D),('fill',D),('flags',D),('show',W.WORD),('reserved2_len',W.WORD),('reserved2',P),('stdin',H),('stdout',H),('stderr',H)]

class Process(C.Structure):
    _fields_ = [('process',H),('thread',H),('pid',D),('tid',D)]

class Memory(C.Structure):
    _fields_ = [('cb',D),('page_fault_count',D),('peak_working_set',S),('working_set',S),('quota_peak_paged',S),('quota_paged',S),('quota_peak_nonpaged',S),('quota_nonpaged',S),('pagefile',S),('peak_pagefile',S),('private',S)]

class TcpRow(C.Structure):
    _fields_ = [(name,D) for name in ('state','local','local_port','remote','remote_port','pid')]

class TcpData(C.Structure):
    _fields_ = [(name,Q) for name in ('bytes_out','data_segs_out','bytes_in','data_segs_in','segs_out','segs_in')] + [(name,D) for name in ('soft_errors','soft_reason','snd_una','snd_nxt','snd_max')] + [('thru_acked',Q),('rcv_nxt',D),('thru_received',Q)]

class WinError(RuntimeError): pass

def require_windows():
    if os.name != 'nt':
        raise WinError('Windows-only native process job; no substitute process launch.')

def _api(dll,name,restype,args):
    f=getattr(dll,name); f.restype=restype; f.argtypes=args; return f

def _checked(ok, label):
    if not ok:
        raise WinError(f'{label} failed, Windows error {C.get_last_error()}')
    return ok

def _filetime(ft):
    return int(ft.dwHighDateTime)<<32 | int(ft.dwLowDateTime)

def _fold(path):
    return os.path.normcase(os.path.abspath(os.fspath(path)))

class WindowsJob:
    def __init__(self):
        require_windows()
        self.k=C.WinDLL('kernel32',use_last_error=True)
        self.ps=C.WinDLL('psapi',use_last_error=True)
        self.ip=C.WinDLL('iphlpapi',use_last_error=True)
        self.close_handle=_api(self.k,'CloseHandle',B,[H])
        self.create=_api(self.k,'CreateJobObjectW',H,[P,W.LPCWSTR])
        self.set_info=_api(self.k,'SetInformationJobObject',B,[H,C.c_int,P,D])
        self.query=_api(self.k,'QueryInformationJobObject',B,[H,C.c_int,P,D,C.POINTER(D)])
        self.assign=_api(self.k,'AssignProcessToJobObject',B,[H,H])
        self.in_job=_api(self.k,'IsProcessInJob',B,[H,H,C.POINTER(B)])
        self.create_process=_api(self.k,'CreateProcessW',B,[W.LPCWSTR,W.LPWSTR,P,P,B,D,P,W.LPCWSTR,C.POINTER(Startup),C.POINTER(Process)])
        self.resume=_api(self.k,'ResumeThread',D,[H])
        self.terminate_process=_api(self.k,'TerminateProcess',B,[H,D])
        self.terminate_job=_api(self.k,'TerminateJobObject',B,[H,D])
        self.wait=_api(self.k,'WaitForSingleObject',D,[H,D])
        self.exit_code=_api(self.k,'GetExitCodeProcess',B,[H,C.POINTER(D)])
        self.open_process=_api(self.k,'OpenProcess',H,[D,B,D])
        self.times=_api(self.k,'GetProcessTimes',B,[H]+[C.POINTER(W.FILETIME)]*4)
        self.image=_api(self.k,'QueryFullProcessImageNameW',B,[H,D,W.LPWSTR,C.POINTER(D)])
        self.memory=_api(self.ps,'GetProcessMemoryInfo',B,[H,C.POINTER(Memory),D])
        self.io=_api(self.k,'GetProcessIoCounters',B,[H,C.POINTER(Io)])
        self.tcp_table=_api(self.ip,'GetExtendedTcpTable',D,[P,C.POINTER(D),B,D,C.c_int,D])
        self.tcp_estats=_api(self.ip,'GetPerTcpConnectionEStats',D,[P,C.c_int,P,D,D,P,D,D,P,D,D])
        self.handle=_checked(self.create(None,None),'CreateJobObject')
        self.driver=None
        self.drained=False
        lim=Limits();lim.basic.flags=0x2000 # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        try: _checked(self.set_info(self.handle,9,C.byref(lim),C.sizeof(lim)),'Job kill-on-close')
        except Exception:
            self.close_handle(self.handle); self.handle=None; raise

    def launch(self,args,*,cwd,env,stdout,stderr):
        """Only a single explicit driver per Job. On any failure the suspended
        child is killed using the exact returned handle, before it can run."""
        import msvcrt
        if self.driver is not None or not self.handle: raise WinError('Job not fresh')
        if not os.path.isabs(args[0]): raise WinError('Executable must be explicit absolute path')
        argv=C.create_unicode_buffer(subprocess.list2cmdline([str(x) for x in args]))
        env_pairs=sorted(env.items(),key=lambda kv:kv[0].upper())
        if any('\0' in k or '\0' in v or '=' in k for k,v in env_pairs): raise WinError('Invalid child environment')
        block=C.create_unicode_buffer('\0'.join(f'{k}={v}' for k,v in env_pairs)+'\0\0')
        info=Startup();info.cb=C.sizeof(info);info.flags=0x100|1;info.show=0
        proc=Process()
        with open(os.devnull,'rb') as null:
            handles=[msvcrt.get_osfhandle(f.fileno()) for f in (null,stdout,stderr)]
            previous=[os.get_handle_inheritable(h) for h in handles]
            try:
                for h in handles:os.set_handle_inheritable(h,True)
                info.stdin,info.stdout,info.stderr=handles
                _checked(self.create_process(str(args[0]),argv,None,None,True,0x4|0x400|0x08000000,C.cast(block,P),str(cwd),C.byref(info),C.byref(proc)),'CreateProcess suspended')
                try:
                    _checked(self.assign(self.handle,proc.process),'AssignProcessToJobObject')
                    member=B();_checked(self.in_job(proc.process,self.handle,C.byref(member)),'IsProcessInJob')
                    if not member.value:raise WinError('Suspended driver not in owned Job')
                    if self.resume(proc.thread)==0xffffffff:raise WinError('ResumeThread failed')
                except Exception:
                    self.terminate_process(proc.process,125); self.wait(proc.process,5000); self.close_handle(proc.process); raise
                finally:self.close_handle(proc.thread)
                self.driver=proc.process
            finally:
                for h,old in zip(handles,previous):os.set_handle_inheritable(h,old)

    def pids(self):
        """Only OS members of the anonymous Job; no process-name traversal."""
        if not self.handle: return []
        for capacity in (32,128,512,2048):
            class Ids(C.Structure):
                _fields_=[('assigned',D),('count',D),('pids',S*capacity)]
            v=Ids(); size=D()
            if self.query(self.handle,3,C.byref(v),C.sizeof(v),C.byref(size)):
                if v.count>capacity:raise WinError('Impossible owned process list')
                return list(v.pids[:v.count])
            if C.get_last_error()!=234:raise WinError(f'Query owned Job PIDs error {C.get_last_error()}')
        raise WinError('Owned process tree unexpectedly large')

    def poll(self):
        if self.driver is None:raise WinError('Driver not launched')
        code=D();_checked(self.exit_code(self.driver,C.byref(code)),'Driver exit status')
        state=self.wait(self.driver,0)
        if state==258:return None
        if state!=0:raise WinError('Driver wait failed')
        return int(code.value)

    def _tcp(self,pids):
        """Read-only Windows TCP EStats. Do NOT enable collection. No address,
        port, token or unrelated process data leaves this function. Null when
        OS counters are off or unavailable. Current connections only."""
        if not pids:return {}
        size=D();code=self.tcp_table(None,C.byref(size),False,2,5,0)
        if code!=122 or size.value>16*1024*1024:return {}
        buf=C.create_string_buffer(size.value)
        if self.tcp_table(buf,C.byref(size),False,2,5,0)!=0:return {}
        n=D.from_buffer_copy(buf.raw[:4]).value
        if 4+n*C.sizeof(TcpRow)>size.value:return {}
        out={}
        for i in range(n):
            row=TcpRow.from_buffer_copy(buf,4+i*C.sizeof(TcpRow))
            if row.pid not in pids or row.state!=5 or (row.local&255)!=127 or (row.remote&255)!=127:continue
            v=out.setdefault(int(row.pid),[0,0,0,0]);v[0]+=1
            rw=C.c_ubyte();rod=TcpData()
            rc=self.tcp_estats(C.byref(row),1,C.byref(rw),0,C.sizeof(rw),None,0,0,C.byref(rod),0,C.sizeof(rod))
            if rc==0 and rw.value:
                v[1]+=1;v[2]+=int(rod.bytes_out);v[3]+=int(rod.bytes_in)
        return out

    def sample(self,allowed_exe):
        """Read only exact owned game/test executable handles. PID generation
        is represented by creation FILETIME; returned labels never include a
        command line or invitation. I/O counters include file/device/network."""
        rows=[];target=_fold(allowed_exe)
        for pid in self.pids():
            h=self.open_process(0x1000|0x0400|0x0010|0x100000,False,pid)
            if not h:continue
            try:
                member=B()
                if not self.in_job(h,self.handle,C.byref(member)) or not member.value:continue
                if self.wait(h,0)!=258:continue
                length=D(32768);img=C.create_unicode_buffer(length.value)
                if not self.image(h,0,img,C.byref(length)) or _fold(img.value)!=target:continue
                created,exited,kernel,user=[W.FILETIME() for _ in range(4)]
                if not self.times(h,C.byref(created),C.byref(exited),C.byref(kernel),C.byref(user)):continue
                m=Memory();m.cb=C.sizeof(m);io=Io()
                mem_ok=self.memory(h,C.byref(m),m.cb);io_ok=self.io(h,C.byref(io))
                # Query TCP while process handle is still a live exact job member.
                tcp=self._tcp({int(pid)}).get(int(pid))
                if self.wait(h,0)!=258:continue
                rows.append(dict(pid=int(pid),creation_filetime=_filetime(created),cpu_s=(_filetime(kernel)+_filetime(user))/1e7,
                    working_set_bytes=int(m.working_set) if mem_ok else None,private_bytes=int(m.private) if mem_ok else None,
                    io_read_bytes=int(io.read_bytes) if io_ok else None,io_write_bytes=int(io.write_bytes) if io_ok else None,io_other_bytes=int(io.other_bytes) if io_ok else None,
                    tcp_active_connections=tcp[0] if tcp else None,tcp_estats_available_connections=tcp[1] if tcp else None,
                    tcp_active_bytes_out=tcp[2] if tcp and tcp[0]==tcp[1] else None,tcp_active_bytes_in=tcp[3] if tcp and tcp[0]==tcp[1] else None))
            finally:self.close_handle(h)
        return rows

    def stop(self):
        """Terminate only members of our job. No process-by-name kill."""
        if self.handle and self.pids():
            # Keep exact verified member handles through termination. A PID
            # disappearing from the job list can precede Windows completing
            # file-handle teardown; wait on these process objects, not names.
            held=[]
            try:
                for pid in self.pids():
                    h=self.open_process(0x1000|0x100000,False,pid)
                    if not h:continue
                    member=B()
                    if self.in_job(h,self.handle,C.byref(member)) and member.value:held.append(h)
                    else:self.close_handle(h)
                _checked(self.terminate_job(self.handle,124),'Terminate owned Job')
                end=time.monotonic()+10
                for h in held:
                    remaining=max(0,int((end-time.monotonic())*1000))
                    if self.wait(h,remaining)!=0:raise WinError('Owned process teardown not confirmed')
                while self.pids() and time.monotonic()<end:time.sleep(.05)
                if self.pids():raise WinError('Owned Job still draining; no outside process touched')
            finally:
                for h in held:self.close_handle(h)

    def close(self):
        try:
            self.stop();self.drained=True
        finally:
            if self.driver:self.close_handle(self.driver);self.driver=None
            if self.handle:self.close_handle(self.handle);self.handle=None
    def __enter__(self):return self
    def __exit__(self,*_):self.close()
