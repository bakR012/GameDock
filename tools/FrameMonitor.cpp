// SPDX-License-Identifier: 0BSD
// Copyright (c) 2027 GameDock contributors
// Permission to use, copy, modify, and/or distribute this software for any
// purpose with or without fee is hereby granted.
// THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
// WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
// MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
// ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
// WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
// ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
// OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
//
// Standalone Windows frame monitor. The license above covers this source
// only. The compiled client uses NVIDIA's separately licensed SDK loader.
// This software contains source code provided by NVIDIA Corporation.
// Read a PID (u32 LE) from stdin. Reply with FPS and age in ms (u32 LE each).
// PID zero pauses measurement. EOF closes the session. No benchmark or log.
#define NOMINMAX
#include <windows.h>
#include <FvSDK.h>
#include <cmath>
#include <cstdint>
#include <vector>
#include <algorithm>

struct Reply { uint32_t fps = 0, age = 0; };
static_assert(sizeof(Reply) == 8);

class Monitor {
    FvSession session = nullptr;
    std::vector<AvgFPS> rows;
    bool active = false;
public:
    bool prepare() {
        FvMetricType metric = eAvgFPS;
        return FvSDK_CreateSession(&session) == FV_SUCCESS && session &&
               FvSDK_EnableMetrics(session, &metric, 1) == FV_SUCCESS;
    }
    ~Monitor() {
        pause();
        if (session) FvSDK_DestroySession(session);
    }
    void pause() {
        if (active) FvSDK_StopSession(session);
        active = false;
        rows.clear();
    }
    Reply poll(uint32_t pid) {
        if (!pid) { pause(); return {}; }
        if (!active) {
            const auto rc = FvSDK_StartSession(session);
            active = rc == FV_SUCCESS || rc == FV_SDK_SESSION_IN_PROGRESS;
        }
        if (!active || FvSDK_SampleData(session, FVSDK_SAMPLEDATA_DONOTWAIT) != FV_SUCCESS) return {};
        Samples data;
        data.type = eAvgFPS;
        data.mData = nullptr;
        const auto size = FvSDK_ReadData(session, &data, 1);
        if ((size != FV_SUCCESS && size != FV_MORE_DATA && size != FV_INSUFFICIENT_BUFFER)
            || !data.mNumSamples || data.mNumSamples > 4096) return {};
        rows.resize(data.mNumSamples);
        data.mData = rows.data();
        const auto rc = FvSDK_ReadData(session, &data, 1);
        if ((rc != FV_SUCCESS && rc != FV_MORE_DATA) || data.mNumSamples > rows.size()) return {};
        LARGE_INTEGER ticks{}, frequency{};
        if (!QueryPerformanceCounter(&ticks) || !QueryPerformanceFrequency(&frequency) ||
            frequency.QuadPart <= 0) return {};
        const uint64_t now = ticks.QuadPart, hz = frequency.QuadPart;
        uint64_t last = 0;
        Reply result{};
        for (size_t i = 0; i < data.mNumSamples; i++) {
            const auto& row = rows[i];
            const double value = row.mFPS.AvgFPS;
            const uint64_t at = row.mTimestamp;
            if (row.mFPS.PID != pid || at > now || now - at >= hz || at < last ||
                !std::isfinite(value) || value < 1 || value > 99999) continue;
            const uint32_t fps = uint32_t(std::round(value));
            if (at == last && fps <= result.fps) continue;
            last = at;
            result = {fps, uint32_t((now - at) * 1000 / hz)};
        }
        return result;
    }
};

static int serve(HANDLE input, HANDLE output) {
    Monitor monitor;
    if (!monitor.prepare()) return 3;
    uint32_t pid = 0;
    DWORD count = 0;
    while (ReadFile(input, &pid, sizeof(pid), &count, nullptr) && count == sizeof(pid)) {
        const auto reply = monitor.poll(pid);
        if (!WriteFile(output, &reply, sizeof(reply), &count, nullptr) || count != sizeof(reply)) break;
    }
    return 0;
}

int main() {
    const auto input = GetStdHandle(STD_INPUT_HANDLE), output = GetStdHandle(STD_OUTPUT_HANDLE);
    if (GetFileType(input) != FILE_TYPE_PIPE || GetFileType(output) != FILE_TYPE_PIPE) return 1;
    if (!SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS)) return 2;
    auto dir = AddDllDirectory(L"C:\\Program Files\\NVIDIA Corporation\\FrameViewSDK\\SDK\\Public_Release");
    if (!dir || FvSDK_Initialize() != FV_SUCCESS) return 2;
    int rc = serve(input, output);
    FvSDK_Shutdown();
    RemoveDllDirectory(dir);
    return rc;
}
