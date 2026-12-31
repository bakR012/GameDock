// Synthetic DXGI workload for Windows CI only. No game or GPU driver required.
#include <windows.h>
#include <d3d11.h>
#include <wrl/client.h>
#include <chrono>
#include <thread>
using Microsoft::WRL::ComPtr;

int main() {
    HWND h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, L"STATIC", L"",
        WS_POPUP, 10, 10, 48, 48, nullptr, nullptr, nullptr, nullptr);
    if (!h) return 1;
    ShowWindow(h, SW_SHOWNOACTIVATE);
    DXGI_SWAP_CHAIN_DESC d{};
    d.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    d.SampleDesc.Count = 1;
    d.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
    d.BufferCount = 2;
    d.OutputWindow = h;
    d.Windowed = true;
    d.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
    ComPtr<ID3D11Device> dev;
    ComPtr<ID3D11DeviceContext> ctx;
    ComPtr<IDXGISwapChain> chain;
    if (FAILED(D3D11CreateDeviceAndSwapChain(nullptr, D3D_DRIVER_TYPE_WARP, nullptr,
        0, nullptr, 0, D3D11_SDK_VERSION, &d, &chain, &dev, nullptr, &ctx))) return 2;
    ComPtr<ID3D11Texture2D> tex;
    ComPtr<ID3D11RenderTargetView> target;
    if (FAILED(chain->GetBuffer(0, IID_PPV_ARGS(&tex))) ||
        FAILED(dev->CreateRenderTargetView(tex.Get(), nullptr, &target))) return 3;
    auto start = std::chrono::steady_clock::now();
    for (int i = 1; i <= 180; ++i) {
        MSG msg{};
        while (PeekMessageW(&msg, nullptr, 0, 0, PM_REMOVE)) DispatchMessageW(&msg);
        float rgba[] = {i / 360.f, .1f, .2f, 1.f};
        ctx->ClearRenderTargetView(target.Get(), rgba);
        if (FAILED(chain->Present(0, 0))) return 4;
        std::this_thread::sleep_until(start + std::chrono::microseconds(i*1000000/30));
    }
    return 0;
}
