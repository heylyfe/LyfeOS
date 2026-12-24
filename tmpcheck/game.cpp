#include <windows.h>
#include <d3d11.h>
#include <stdlib.h>
#pragma comment(lib,"d3d11.lib")
#pragma comment(lib,"user32.lib")
int main(int argc,char**argv){ int every=argc>1?atoi(argv[1]):0; int secs=argc>2?atoi(argv[2]):90;
 WNDCLASSA c={}; c.lpfnWndProc=DefWindowProcA; c.lpszClassName="g"; c.hInstance=GetModuleHandle(0); RegisterClassA(&c);
 int w=GetSystemMetrics(0),h=GetSystemMetrics(1);
 HWND win=CreateWindowExA(WS_EX_TOPMOST,"g","g",WS_POPUP|WS_VISIBLE,0,0,w,h,0,0,c.hInstance,0);
 DXGI_SWAP_CHAIN_DESC d={}; d.BufferCount=2; d.BufferDesc.Width=64; d.BufferDesc.Height=64; d.BufferDesc.Format=DXGI_FORMAT_R8G8B8A8_UNORM;
 d.BufferUsage=DXGI_USAGE_RENDER_TARGET_OUTPUT; d.OutputWindow=win; d.SampleDesc.Count=1; d.Windowed=TRUE; d.SwapEffect=DXGI_SWAP_EFFECT_FLIP_DISCARD;
 IDXGISwapChain*s;ID3D11Device*dev;ID3D11DeviceContext*x; if(FAILED(D3D11CreateDeviceAndSwapChain(0,D3D_DRIVER_TYPE_WARP,0,0,0,0,D3D11_SDK_VERSION,&d,&s,&dev,0,&x))) return 9;
 keybd_event(VK_MENU,0,0,0); SetForegroundWindow(win); keybd_event(VK_MENU,0,2,0);
 LARGE_INTEGER f,t,b; QueryPerformanceFrequency(&f); QueryPerformanceCounter(&b); double next=0; long n=0;
 for(;;){ MSG m; while(PeekMessage(&m,0,0,0,1)) DispatchMessage(&m);
  double now; do{ QueryPerformanceCounter(&t); now=double(t.QuadPart-b.QuadPart)/f.QuadPart; }while(now<next);
  if(now>secs) break; next=now+0.010; n++; if(every&&n%every==0) next=now+0.030;
  s->Present(0,DXGI_PRESENT_TEST); s->Present(0,0); }
 return 0; }
