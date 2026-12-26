// E148 proof only: process-specific WASAPI loopback, not a microphone or global capture.
// Win32 API: https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/
// Build with MSVC + Windows SDK 20348 or newer: cl /EHsc /std:c++17 review_process_audio.cpp ole32.lib mmdevapi.lib
#include <Windows.h>
#include <audioclient.h>
#include <audioclientactivationparams.h>
#include <mmdeviceapi.h>
#include <wrl.h>
#include <fstream>
#include <filesystem>
#include <iostream>
#include <vector>
#include <stdexcept>
#include <string>
#include <chrono>
using namespace Microsoft::WRL;
using namespace std::chrono;

struct ActivateResult : RuntimeClass<RuntimeClassFlags<ClassicCom>, FtmBase, IActivateAudioInterfaceCompletionHandler> {
    HANDLE done = CreateEventW(nullptr, TRUE, FALSE, nullptr);
    HRESULT result = E_FAIL;
    ComPtr<IAudioClient> client;
    ~ActivateResult() { CloseHandle(done); }
    STDMETHOD(ActivateCompleted)(IActivateAudioInterfaceAsyncOperation* operation) override {
        ComPtr<IUnknown> unknown;
        HRESULT activated = E_FAIL;
        result = operation->GetActivateResult(&activated, &unknown);
        if (SUCCEEDED(result)) result = activated;
        if (SUCCEEDED(result)) result = unknown.As(&client);
        SetEvent(done);
        return S_OK;
    }
};
void check(HRESULT hr) { if (FAILED(hr)) { std::cerr << "HRESULT=0x" << std::hex << (unsigned)hr << "\n"; throw std::runtime_error("WASAPI failed"); } }
long long unix_ms() { return duration_cast<milliseconds>(system_clock::now().time_since_epoch()).count(); }
template<class T> void scalar(std::ostream& out, T value) { out.write(reinterpret_cast<const char*>(&value), sizeof(T)); }
void wav_header(std::ostream& out, uint32_t bytes) {
    out.seekp(0); out.write("RIFF", 4); scalar(out, uint32_t(36 + bytes));
    out.write("WAVEfmt ", 8); scalar(out, uint32_t(16)); scalar(out, uint16_t(1));
    scalar(out, uint16_t(2)); scalar(out, uint32_t(44100)); scalar(out, uint32_t(176400));
    scalar(out, uint16_t(4)); scalar(out, uint16_t(16)); out.write("data", 4); scalar(out, bytes);
}
int wmain(int argc, wchar_t** argv) {
    // PID is passed by the review driver from its newly launched game only.
    if (argc != 5) { std::wcerr << L"Usage: review_process_audio game-PID out.wav ready-file stop-file\n"; return 2; }
    try {
        const auto pid = std::stoul(argv[1]);
        HANDLE target = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, FALSE, pid);
        wchar_t name[32768]; DWORD count = 32768;
        if (!target || !QueryFullProcessImageNameW(target, 0, name, &count) || std::filesystem::path(name).filename() != L"eisplanet.exe") throw std::runtime_error("Capture target must be an actual Eisplanet process");
        auto outpath = std::filesystem::path(argv[2]);
        auto ready = std::filesystem::path(argv[3]); auto stop = std::filesystem::path(argv[4]);
        if (std::filesystem::exists(outpath) || std::filesystem::exists(ready) || std::filesystem::exists(stop)) throw std::runtime_error("Fresh evidence paths required");
        check(CoInitializeEx(nullptr, COINIT_MULTITHREADED));
        AUDIOCLIENT_ACTIVATION_PARAMS settings{};
        settings.ActivationType = AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK;
        settings.ProcessLoopbackParams.TargetProcessId = pid;
        settings.ProcessLoopbackParams.ProcessLoopbackMode = PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE;
        PROPVARIANT params{}; params.vt = VT_BLOB;
        params.blob.cbSize = sizeof(settings); params.blob.pBlobData = reinterpret_cast<BYTE*>(&settings);
        auto activation = Make<ActivateResult>();
        ComPtr<IActivateAudioInterfaceAsyncOperation> operation;
        check(ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, __uuidof(IAudioClient), &params, activation.Get(), &operation));
        if (WaitForSingleObject(activation->done, 5000) != WAIT_OBJECT_0) throw std::runtime_error("Activation timeout");
        check(activation->result);
        WAVEFORMATEX fmt{}; fmt.wFormatTag = WAVE_FORMAT_PCM; fmt.nChannels = 2; fmt.nSamplesPerSec = 44100;
        fmt.wBitsPerSample = 16; fmt.nBlockAlign = 4; fmt.nAvgBytesPerSec = 176400;
        auto client = activation->client;
        check(client->Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, 0, 0, &fmt, nullptr));
        ComPtr<IAudioCaptureClient> capture;
        check(client->GetService(IID_PPV_ARGS(&capture)));
        HANDLE sample = CreateEventW(nullptr, FALSE, FALSE, nullptr);
        check(client->SetEventHandle(sample));
        std::ofstream out(outpath, std::ios::binary);
        if (!out) throw std::runtime_error("Cannot write output");
        wav_header(out, 0); uint32_t bytes = 0;
        long long start = unix_ms();
        check(client->Start());
        { std::ofstream marker(ready); marker << "start_unix_ms=" << start << "\npid=" << pid << "\n"; }
        uint32_t packets = 0, discontinuities = 0;
        while (!std::filesystem::exists(stop) && unix_ms() - start < 45000 && WaitForSingleObject(target, 0) == WAIT_TIMEOUT) {
            WaitForSingleObject(sample, 60);
            UINT32 pending = 0;
            check(capture->GetNextPacketSize(&pending));
            while (pending) {
                BYTE* data = nullptr; UINT32 frames = 0; DWORD flags = 0; UINT64 position=0, qpc=0;
                check(capture->GetBuffer(&data, &frames, &flags, &position, &qpc));
                // The first packet may be flagged discontinuous after start.
                if (packets && (flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY)) ++discontinuities;
                const auto count_bytes = frames * 4;
                if ((flags & AUDCLNT_BUFFERFLAGS_SILENT) || !data) {
                    std::vector<char> silent(count_bytes, 0); out.write(silent.data(), count_bytes);
                } else out.write(reinterpret_cast<const char*>(data), count_bytes);
                ++packets; bytes += count_bytes;
                check(capture->ReleaseBuffer(frames));
                check(capture->GetNextPacketSize(&pending));
            }
        }
        check(client->Stop()); wav_header(out, bytes); out.close();
        std::cout << "process-only WASAPI capture pid=" << pid << " packets=" << packets << " discontinuities=" << discontinuities << " bytes=" << bytes << " elapsed_ms=" << unix_ms()-start << "\n";
        CloseHandle(sample); CloseHandle(target);
        // COM objects are released by RAII before process exit.
        return bytes ? 0 : 3;
    } catch (const std::exception& e) { std::cerr << e.what() << "\n"; return 1; }
}
