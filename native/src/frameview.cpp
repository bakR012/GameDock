// Local adapter for the installed x64 FrameView SDK. No driver, benchmark or log capture.
#include <windows.h>
#include <FvSDK.h>
#include <cmath>
#include <vector>

static FvSession session;
static std::vector<AvgFPS> buf;
static DLL_DIRECTORY_COOKIE sdkDir;
static bool initialized;
static bool running;

extern "C" void gd_frames_pause() noexcept {
    if (running) FvSDK_StopSession(session);
    running = false;
    std::vector<AvgFPS>().swap(buf);
}

extern "C" void gd_frames_close() noexcept {
    gd_frames_pause();
    if (session) {
        FvSDK_DestroySession(session);
        session = nullptr;
    }
    if (initialized) FvSDK_Shutdown();
    initialized = false;
    if (sdkDir) RemoveDllDirectory(sdkDir);
    sdkDir = nullptr;
}

extern "C" bool gd_frames_open() noexcept {
    // Prepare the session before a game starts. Do not start sampling here.
    // Keep the working directory and PATH out of the preview's DLL search.
    if (!SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS)) return false;
    sdkDir = AddDllDirectory(L"C:\\Program Files\\NVIDIA Corporation\\FrameViewSDK\\SDK\\Public_Release");
    if (!sdkDir) return false;
    if (FvSDK_Initialize() != FV_SUCCESS) return false;
    initialized = true;
    if (FvSDK_CreateSession(&session) != FV_SUCCESS || !session) return false;
    FvMetricType kind = eAvgFPS;
    return FvSDK_EnableMetrics(session, &kind, 1) == FV_SUCCESS;
}

extern "C" bool gd_frames_resume() noexcept {
    if (!session) return false;
    if (running) return true;
    const auto status = FvSDK_StartSession(session);
    running = status == FV_SUCCESS || status == FV_SDK_SESSION_IN_PROGRESS;
    return running;
}

extern "C" double gd_frames_read(unsigned pid, unsigned long long *age_ms) noexcept {
    if (!running || !pid || !age_ms || FvSDK_SampleData(session, FVSDK_SAMPLEDATA_DONOTWAIT) != FV_SUCCESS) return 0;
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
    // A batch may span a frame cap change. Do not pick a high rate from
    // an earlier timestamp or refresh the age of a repeated sample.
    if (freq.QuadPart <= 0) return 0;
    ULONGLONG latest = 0;
    double best = 0;
    for (size_t i=0; i<batch.mNumSamples; ++i) {
        const auto &row = buf[i];
        if (row.mFPS.PID != pid || row.mTimestamp > static_cast<ULONGLONG>(now.QuadPart) ||
            now.QuadPart - row.mTimestamp > static_cast<ULONGLONG>(freq.QuadPart)) continue;
        double rate = row.mFPS.AvgFPS;
        if (!std::isfinite(rate) || rate < 1 || rate >= 100000) continue;
        if (row.mTimestamp > latest || (row.mTimestamp == latest && rate > best)) {
            latest = row.mTimestamp;
            best = rate;
        }
    }
    buf.clear();
    if (latest) *age_ms = (now.QuadPart - latest) * 1000 / freq.QuadPart;
    return best;
}
