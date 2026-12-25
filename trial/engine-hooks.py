# Test hooks for the engine: python trial\engine-hooks.py on, then build WebKit (scripts\build-webkit.ps1 -AsIs),
# run the tests, then "off" and build again. Never ship an engine with the hooks in it.
#   CRISP_TEST_DPI=120|144      the page is drawn for this screen scaling (frames-shell.ps1 -Dpi)
#   CRISP_TEST_ATTACK=paint     the process of a frame sends red pictures for the whole window, and says how the window is drawn
#   CRISP_TEST_ATTACK=guess     the process of a frame draws itself into the frames numbered 1 to 400, and near its own number
#   CRISP_TEST_OPEN=1           with the two defences taken out, to show that the attacks work at all (attack-shell.ps1)
#   CRISP_TEST_LIE=<file>       page processes read "<what> <to> <pid> <handle>" from it and lie: what 1 = say it is process <pid> when a
#                               connection starts, 2 = say its handles are <handle> of process <pid>; to 1 = the browser process,
#                               0 = the network and the drawing process (apart-shell.ps1). The file must be readable for S-1-15-2-1.
#   CRISP_TEST_DAMAGE=<file>    compares every partly drawn picture with a whole one and counts the wrong ones. The drawing
#                               process is sandboxed: the folder needs modify rights for S-1-15-2-1 and a Low label.
#   CRISP_TEST_LOSS=t5;<file>   the drawing process ends itself at its 5th tile (t), finished painting (f) or picture (u), the next one
#                               too, and the third one stays (loss-shell.ps1). The file counts them; same rights as above.
import os, sys
B = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'third_party', 'WebKit', 'Source', '')
M='/*HOOK*/'; on=sys.argv[1]=='on'
def lines(name,adds):
    t=open(B+name,encoding='utf-8',newline='').read()
    t=''.join(l for l in t.splitlines(True) if M not in l)
    if on:
        for where,new in adds:
            assert t.count(where)==1,(name,t.count(where),where)
            t=t.replace(where,where+''.join(M+' '+n+'\n' for n in new))
    open(B+name,'w',encoding='utf-8',newline='').write(t); print(sys.argv[1],name)
lines('WebCore/platform/win/GDIUtilities.cpp',[('float deviceScaleFactorForWindow(HWND window)\n{\n',['if (const char* dpi = getenv("CRISP_TEST_DPI")) return atoi(dpi) / 96.0f;'])])
lines('WebKit/UIProcess/RemotePageDrawingAreaProxy.cpp',[
 ('void RemotePageDrawingAreaProxy::didReceiveMessage(IPC::Connection& connection, IPC::Decoder& decoder)\n{\n',
  ['if (getenv("CRISP_TEST_OPEN")) { if (RefPtr drawingArea = m_drawingArea.get()) drawingArea->didReceiveMessage(connection, decoder); return; }'])])
lines('WebKit/UIProcess/WebFrameProxy.cpp',[
 ('only the frame\'s own process and the one that shows the frame are told.\nstatic LayerHostingContextIdentifier generateLayerHostingContextIdentifier()\n{\n',
  ['if (getenv("CRISP_TEST_OPEN")) return LayerHostingContextIdentifier::generate();'])])
lines('WebKit/Platform/IPC/win/ConnectionWin.cpp',[
 ('static Lock brokeredPeersLock;\n',['static bool testLie(int what, bool toBrowser, unsigned& pid, unsigned& handle) { static const char* path = getenv("CRISP_TEST_LIE"); if (!path || !currentProgramIs(L"\\\\WebKitWebProcess.exe")) return false;',
  'FILE* file = fopen(path, "r"); if (!file) return false; int kind = 0, to = 0; int n = fscanf(file, "%d %d %u %u", &kind, &to, &pid, &handle); fclose(file); return n == 4 && kind == what && to == toBrowser && pid != ::GetCurrentProcessId(); }']),
 ('    static_assert(sizeof(hello) == sizeof(m_helloBuffer));\n',['if (unsigned pid, handle; testLie(1, m_trustedPeer, pid, handle)) hello[2] = pid;']),
 ('            values.append(value);\n        }\n    }\n',['if (unsigned pid, handle; !values.isEmpty() && testLie(2, m_trustedPeer, pid, handle)) { trailer.senderProcessID = pid; trailer.transfer = static_cast<uint32_t>(HandleTransfer::Pull); for (auto& value : values) value = handle; }'])])
attack='''static MonotonicTime s_lastAttack;
const char* attack = getenv("CRISP_TEST_ATTACK");
if (attack && !m_webPage->mainWebFrame().isRootFrame() && !m_rootLayers.isEmpty() && MonotonicTime::now() - s_lastAttack > 1_s) {
s_lastAttack = MonotonicTime::now();
if (!strcmp(attack, "paint")) for (uint64_t state = 0; state < 30; ++state) for (int kind = 0; kind < 3; ++kind) {
IntSize whole { 1200, 800 }; RefPtr red = ShareableBitmap::create({ whole }); if (!red) break;
auto pixels = red->mutableSpan(); for (size_t i = 0; i + 3 < pixels.size(); i += 4) { pixels[i] = 0; pixels[i + 1] = 0; pixels[i + 2] = 255; pixels[i + 3] = 255; }
UpdateInfo info; info.viewSize = m_webPage->size(); info.deviceScaleFactor = 1; info.updateScaleFactor = 1; info.updateRectBounds = { { }, whole }; info.updateRects.append(info.updateRectBounds); info.bitmapHandle = red->createHandle();
if (kind == 0) send(Messages::DrawingAreaProxy::Update(state, WTF::move(info)));
if (kind == 1) send(Messages::DrawingAreaProxy::EnterAcceleratedCompositingMode(state, { }));
if (kind == 2) send(Messages::DrawingAreaProxy::Update(state, WTF::move(info))); }
if (!strcmp(attack, "guess")) { auto frame = WebProcess::singleton().webFrame(m_rootLayers[0].frameID); auto mine = frame ? frame->layerHostingContextIdentifier() : Markable<LayerHostingContextIdentifier> { };
for (int n = 1; n <= 1600; ++n) { uint64_t id = n <= 400 ? n : n <= 800 ? (1ull << 32) + n - 400 : mine ? mine->toUInt64() + n - 1200 : 0; if (!LayerHostingContextIdentifier::isValidIdentifier(id) || (mine && id == mine->toUInt64())) continue;
WCUpdateInfo guess; guess.viewport = { 300, 200 }; guess.rootLayer = m_rootLayers[0].layer->primaryLayerID(); guess.remoteContextHostedIdentifier = LayerHostingContextIdentifier { id }; guess.needsWholePicture = false;
m_remoteWCLayerTreeHostProxy->update(WTF::move(guess), [](auto) { }); } } }'''.split('\n')
lines('WebKit/WebProcess/WebPage/wc/DrawingAreaWC.cpp',[
 ('    if (m_inUpdateRendering)\n        return;\n    SetForScope change(m_inUpdateRendering, true);\n',attack)])
lines('WebKit/GPUProcess/graphics/wc/WCScene.cpp', [
 ('        result = readPicture(update.viewport, area, update.needsWholePicture);\n', '''if (const char* path = readPixel ? getenv("CRISP_TEST_DAMAGE") : nullptr) { static FILE* log = fopen(path, "a"); static unsigned parts, wholes, wrong; static double share;
bool part = area.size() != update.viewport; part ? ++parts : ++wholes; share += part ? 100.0 * area.width() * area.height() / update.viewport.width() / update.viewport.height() : 0;
if (part && lastPicture().scene == this) { rootLayer->paint(*m_textureMapper); Vector<uint8_t> all(pixelOffset(update.viewport, 0, update.viewport.height()));
glReadPixels(0, 0, update.viewport.width(), update.viewport.height(), GL_BGRA, GL_UNSIGNED_BYTE, all.mutableSpan().data());
WebCore::IntRect rect = difference(all.span(), { { }, update.viewport }, lastPicture().pixels.span(), update.viewport);
int worst = 0; auto a = all.span(); auto b = lastPicture().pixels.span(); if (!rect.isEmpty()) for (int y = rect.y(); y < rect.maxY(); ++y) for (int x = rect.x() * 4; x < rect.maxX() * 4; ++x) worst = std::max(worst, abs(a[pixelOffset(update.viewport, 0, y) + x] - b[pixelOffset(update.viewport, 0, y) + x]));
if (worst) { ++wrong; if (log && wrong < 40) fprintf(log, "WRONG by %d at %d,%d %dx%d, area %d,%d %dx%d\\n", worst, rect.x(), rect.y(), rect.width(), rect.height(), area.x(), area.y(), area.width(), area.height()); } }
if (log && !((parts + wholes) % 20)) { fprintf(log, "%lu parts %u (mean %.1f%%) wholes %u wrong %u\\n", GetCurrentProcessId(), parts, parts ? share / parts : 0, wholes, wrong); fflush(log); } }'''.split('\n'))])
loss='''static void testLoss(char kind) { static const char* plan = getenv("CRISP_TEST_LOSS"); if (!plan || *plan != kind) return; static std::atomic<int> count; if (++count != atoi(plan + 1)) return;
FILE* file = fopen(strchr(plan, ';') + 1, "ab"); if (!file) return; fseek(file, 0, SEEK_END); if (ftell(file) >= 2) { fclose(file); return; } fputc(kind, file); fclose(file); TerminateProcess(GetCurrentProcess(), 7); }'''.split('\n')
lines('WebKit/GPUProcess/graphics/RemoteRenderingBackend.cpp',[
 ('namespace WebKit {\nusing namespace WebCore;\n',loss),
 ('void RemoteRenderingBackend::flush(IPC::Semaphore&& semaphore)\n{\n',["testLoss('f');"]),
 ('std::optional<ImageBufferBackendHandle>&& backingStore, RenderingResourceIdentifier identifier, RemoteGraphicsContextIdentifier contextIdentifier)\n{\n    assertIsCurrent(workQueue());\n',["testLoss('t');"])])
lines('WebKit/GPUProcess/graphics/wc/RemoteWCLayerTreeHost.cpp',[
 ('namespace WebKit {\n',loss),
 ('update = WTF::move(update), completionHandler = WTF::move(completionHandler)]() mutable {\n',["testLoss('u');"])])
