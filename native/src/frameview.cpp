// Local adapter for the installed x64 FrameView SDK. No driver, benchmark or log capture.
#include <windows.h>
#include <FvSDK.h>
#include <cmath>
#include <vector>

static FvSession session;
static std::vector<AvgFPS> buf;
static HMODULE sdk;
static bool initialized;

extern "C" void gd_frames_close() noexcept {
    if (session) {
        FvSDK_StopSession(session);
        FvSDK_DestroySession(session);
        session = nullptr;
    }
    if (initialized) FvSDK_Shutdown();
    initialized = false;
    if (sdk) FreeLibrary(sdk);
    sdk = nullptr;
    std::vector<AvgFPS>().swap(buf);
}

extern "C" bool gd_frames_open() noexcept {
    // Resolve only the installed vendor DLL in the machine's protected program directory.
    sdk = LoadLibraryExW(L"C:\\Program Files\\NVIDIA Corporation\\FrameViewSDK\\SDK\\Public_Release\\FvSDK_x64.dll",
        nullptr, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!sdk) return false;
    if (FvSDK_Initialize() != FV_SUCCESS) return false;
    initialized = true;
    if (FvSDK_CreateSession(&session) != FV_SUCCESS || !session) return false;
    FvMetricType kind = eAvgFPS;
    if (FvSDK_EnableMetrics(session, &kind, 1) != FV_SUCCESS) return false;
    const auto status = FvSDK_StartSession(session);
    return status == FV_SUCCESS || status == FV_SDK_SESSION_IN_PROGRESS;
}

extern "C" double gd_frames_read(unsigned pid) noexcept {
    if (!session || !pid || FvSDK_SampleData(session, FVSDK_SAMPLEDATA_DONOTWAIT) != FV_SUCCESS) return 0;
    Samples batch;
    batch.type = eAvgFPS;
    batch.mData = nullptr;
    auto status = FvSDK_ReadData(session, &batch, 1);
    if ((status != FV_INSUFFICIENT_BUFFER && status != FV_MORE_DATA && status != FV_SUCCESS) ||
        !batch.mNumSamples || batch.mNumSamples > 4096) return 0;
    try { buf.resize(batch.mNumSamples); } catch (...) { return 0; }
    batch.mData = buf.data();
    status = FvSDK_ReadData(session, &batch, 1);
    if ((status != FV_SUCCESS && status != FV_MORE_DATA) || batch.mNumSamples > buf.size()) return 0;
    LARGE_INTEGER now{}, freq{};
    QueryPerformanceCounter(&now);
    QueryPerformanceFrequency(&freq);
    double best = 0;
    for (size_t i=0; i<batch.mNumSamples; ++i) {
        const auto &row = buf[i];
        if (row.mFPS.PID != pid || row.mTimestamp > static_cast<ULONGLONG>(now.QuadPart) ||
            now.QuadPart - row.mTimestamp > static_cast<ULONGLONG>(freq.QuadPart)) continue;
        double rate = row.mFPS.AvgFPS;
        if (std::isfinite(rate) && rate > best && rate < 100000) best = rate;
    }
    buf.clear();
    return best;
}
