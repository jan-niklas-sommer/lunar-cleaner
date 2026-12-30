//! E271 actual current-user Windows Known Folder provider. Called only
//! after immutable product approval and exact installed source verification.
//! No environment fallback, path enumeration, directory creation, file
//! reads, or OS query in today's unapproved candidate/source route.
use super::PlatformUserFolders;

#[cfg(windows)]
mod windows{
    use super::PlatformUserFolders;
    use std::{ffi::{c_void,OsString},os::windows::ffi::OsStringExt,path::PathBuf,ptr};

    #[repr(C)]
    struct Guid{data1:u32,data2:u16,data3:u16,data4:[u8;8]}
    // Windows shell KNOWNFOLDERID values (original FOLDERID_Profile and
    // FOLDERID_LocalAppData). Never query a different user token.
    const PROFILE:Guid=Guid{data1:0x5e6c858f,data2:0x0e22,data3:0x4760,data4:[0x9a,0xfe,0xea,0x33,0x17,0xb6,0x71,0x73]};
    const LOCAL_APP_DATA:Guid=Guid{data1:0xf1b32785,data2:0x6fba,data3:0x4fcf,data4:[0x9d,0x55,0x7b,0x8e,0x7f,0x15,0x70,0x91]};
    const MAX_WIDE_PATH:usize=32_768;

    #[link(name="shell32")]
    unsafe extern "system"{
        fn SHGetKnownFolderPath(id:*const Guid,flags:u32,user:*mut c_void,path:*mut *mut u16)->i32;
    }
    #[link(name="ole32")]
    unsafe extern "system"{
        fn CoTaskMemFree(value:*mut c_void);
    }
    #[link(name="user32")]
    unsafe extern "system"{fn MessageBoxW(owner:*mut c_void,text:*const u16,caption:*const u16,kind:u32)->i32;}
    pub(super) fn report_startup_error(message:&str){
        // Bounded fatal local diagnosis, never path discovery, shell command
        // or a persistent log before immutable product approval.
        let text=message.chars().take(4000).filter(|c|*c!='\0').collect::<String>().encode_utf16().chain(std::iter::once(0)).collect::<Vec<_>>();
        let title="Eisplanet".encode_utf16().chain(std::iter::once(0)).collect::<Vec<_>>();
        // MB_OK | MB_ICONERROR | MB_SETFOREGROUND; actual GUI error surface.
        unsafe{MessageBoxW(ptr::null_mut(),text.as_ptr(),title.as_ptr(),0x0001_0010);}
    }
    struct ShellPath(*mut u16);
    impl Drop for ShellPath{
        fn drop(&mut self){
            // SHGetKnownFolderPath returns a CoTaskMem-allocated PWSTR;
            // its caller frees the returned value even on HRESULT failure.
            if !self.0.is_null(){unsafe{CoTaskMemFree(self.0.cast())};}
        }
    }
    fn known_folder(id:&Guid)->Result<PathBuf,String>{
        let mut output=ShellPath(ptr::null_mut());
        // KF_FLAG_DEFAULT (zero): resolve the actual current-user folder,
        // not DEFAULT_PATH, CREATE, an alternate token or an env variable.
        let status=unsafe{SHGetKnownFolderPath(id,0,ptr::null_mut(),&mut output.0)};
        if status<0||output.0.is_null(){return Err("actual Windows Known Folder unavailable".into());}
        // The Windows API owns this NUL-terminated UTF-16 allocation until
        // ShellPath drops. Read only through its terminator, with a fixed
        // Windows-sized limit; preserve OS path encoding without lossy text.
        let mut len=0;
        while len<MAX_WIDE_PATH&&unsafe{*output.0.add(len)}!=0{len+=1;}
        if len==0||len==MAX_WIDE_PATH{return Err("invalid Windows Known Folder path length".into());}
        let value=unsafe{std::slice::from_raw_parts(output.0,len)};
        let path=PathBuf::from(OsString::from_wide(value));
        if !path.is_absolute(){return Err("relative Windows Known Folder rejected".into());}
        // ProductStartup validates the actual directory and every ancestor,
        // canonical root relation and reparse safety before using this path.
        Ok(path)
    }
    pub(super) fn current_user()->Result<PlatformUserFolders,String>{
        let profile=known_folder(&PROFILE)?;
        let local_app_data=known_folder(&LOCAL_APP_DATA)?;
        Ok(PlatformUserFolders{profile,local_app_data})
    }
}

pub(super) fn current_user()->Result<PlatformUserFolders,String>{
    #[cfg(windows)] {windows::current_user()}
    #[cfg(not(windows))] {Err("normal product Known Folder provider is Windows-only".into())}
}

/// Normal GUI product startup failures have a real visible local diagnosis.
pub(super) fn report_startup_error(message:&str){
    #[cfg(windows)] {windows::report_startup_error(message);}
    #[cfg(not(windows))] {eprintln!("Eisplanet startup: {message}");}
}
