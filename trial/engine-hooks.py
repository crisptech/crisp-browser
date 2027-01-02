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
#   CRISP_TEST_ASK=<folder>     a page process reads "<number> <pid> <kind> <first> <target>" from ask.txt there and asks the network process for
#                               things of the site <target>, with <first> as the page's address; answer-<number>.txt says what it got
#                               (cross-shell.ps1). The network process reads "<number> <path>" from files.txt and asks the browser process
#                               for that file, once for every page process (file-shell.ps1 -Part ask). The folder needs modify rights for
#                               S-1-15-2-1 and S-1-5-12 and a Low label.
#   CRISP_TEST_NOCONTAINER=1    page and drawing processes start without their AppContainer, as if Windows had refused it
#   CRISP_TEST_LOSS=t5;<file>   the drawing process ends itself at its 5th tile (t), finished painting (f) or picture (u), the next one
#                               too, and the third one stays (loss-shell.ps1). The file counts them; same rights as above.
#   CRISP_TEST_SOUND=<file>     the browser process writes every sample it gives to the sound card into <file>.<n>.f32, and for each piece
#                               "<microseconds> <frames> <frames the card still had> <frames waiting> <times it ran dry>" into <file>.<n>.txt
#                               (webaudio-shell.ps1 -Part sound)
#   CRISP_TEST_NODEVICE=1       as on a PC without a sound card
#   CRISP_TEST_NOFMA=<file>     page processes calculate as on a processor without FMA3, and note in <file> what some sums give then;
#                               with a + before the name they only make the note. Same rights as above.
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
lines('WebKit/WebProcess/win/WebProcessMainWin.cpp',[('int WebProcessMain(int argc, char** argv)\n{\n',['if (const char* path = getenv("CRISP_TEST_NOFMA")) { if (*path != \'+\') _set_FMA3_enable(0); if (FILE* file = fopen(path + (*path == \'+\'), "a")) { volatile float x = 0; double sum = 0; for (int i = 0; i < 100000; ++i) { x = i * 0.001f; sum += sinf(x) + expf(-x) + powf(x + 1, 0.3f) + sin(static_cast<double>(x)) + log10f(x + 1); } fprintf(file, "FMA3 %d, sum %a\\n", _get_FMA3_enable(), sum); fclose(file); } }'])])
lines('WebKit/UIProcess/win/WebAudioOutputProxyWin.cpp',[
 ('            applyVolume(destination);\n',['if (const char* path = getenv("CRISP_TEST_SOUND")) { static std::atomic<int> count; static thread_local FILE* sound; static thread_local FILE* notes;',
  'if (!sound) { int number = ++count; char name[600]; snprintf(name, sizeof(name), "%s.%d.f32", path, number); sound = fopen(name, "wb"); snprintf(name, sizeof(name), "%s.%d.txt", path, number); notes = fopen(name, "w"); if (notes) fprintf(notes, "rate %u channels %u short %d\\n", m_sampleRate, m_channels, m_shortDelay); }',
  'if (sound && notes) { fwrite(destination.data(), sizeof(float), destination.size(), sound); fprintf(notes, "%lld %llu %u %llu %u\\n", static_cast<long long>(MonotonicTime::now().secondsSinceEpoch().microseconds()), static_cast<unsigned long long>(frames), padding, static_cast<unsigned long long>(available), m_timesDry); fflush(sound); fflush(notes); } }']),
 ('bool WebAudioOutputProxyWin::openDevice()\n{\n',['if (getenv("CRISP_TEST_NODEVICE")) return false;'])])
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
ask='''static const char* folder = getenv("CRISP_TEST_ASK"); if (folder) { static auto& tick = *new Function<void()>; tick = [this] {
static int last = 0; int number = 0; unsigned pid = 0; char kind[32] = "", first[256] = "", target[256] = ""; int read = 0;
if (FILE* file = fopen(makeUTF8CString(makeString(String::fromLatin1(folder), "\\\\ask.txt"_s)).legacyCStringPointer(), "r")) { read = fscanf(file, "%d %u %31s %255s %255s", &number, &pid, kind, first, target); fclose(file); }
if (read == 5 && pid == ::GetCurrentProcessId() && number != last) { last = number; RefPtr<WebPage> page; RefPtr<LocalFrame> frame;
auto answer = [number](const String& text) { if (FILE* out = fopen(makeUTF8CString(makeString(String::fromLatin1(folder), "\\\\answer-"_s, number, ".txt"_s)).legacyCStringPointer(), "w")) { fprintf(out, "%s", makeUTF8CString(text).legacyCStringPointer()); fclose(out); } };
for (auto& each : m_pageMap.values()) { if (RefPtr core = each->corePage()) { for (auto& root : core->rootFrames()) { frame = root.ptr(); page = each.ptr(); } } }
if (!frame || !page) answer("no page"_s); else { answer("asking"_s);
URL top { String::fromLatin1(first).impl() }, wanted { String::fromLatin1(target).impl() }; SameSiteInfo same { true, true, true }; ClientOrigin origin { SecurityOriginData::fromURL(top), SecurityOriginData::fromURL(wanted) };
Ref network = ensureNetworkProcessConnection(); Ref connection = network->connection(); auto is = [&](const char* name) { return !strcmp(kind, name); }; auto id = page->webPageProxyIdentifier(); auto frameID = frame->frameID();
if (is("cookies")) { auto sent = connection->sendSync(Messages::NetworkConnectionToWebProcess::CookiesForDOM(top, same, wanted, frameID, IncludeSecureCookies::Yes, id), 0); answer(sent.succeeded() ? makeString("got ["_s, std::get<0>(sent.takeReply()), ']') : "stopped"_s); }
if (is("raw")) { auto sent = connection->sendSync(Messages::NetworkConnectionToWebProcess::GetRawCookies(top, same, wanted, frameID, id), 0); if (!sent.succeeded()) answer("stopped"_s); else { auto [cookies] = sent.takeReply(); StringBuilder all; for (auto& cookie : cookies) all.append(cookie.name, '=', cookie.value, ' '); answer(makeString("got ["_s, all.toString(), ']')); } }
if (is("host")) { auto sent = connection->sendSync(Messages::NetworkConnectionToWebProcess::DomCookiesForHost(wanted), 0); if (!sent.succeeded()) answer("stopped"_s); else { auto [cookies] = sent.takeReply(); StringBuilder all; if (cookies) for (auto& cookie : *cookies) all.append(cookie.name, '=', cookie.value, ' '); answer(makeString("got ["_s, all.toString(), ']')); } }
if (is("plant")) { connection->send(Messages::NetworkConnectionToWebProcess::SetCookiesFromDOM(top, same, wanted, frameID, "planted=1; max-age=999"_s, RequiresScriptTrackingPrivacy::No, id), 0); answer("sent"_s); }
if (is("local")) { auto sent = connection->sendSync(Messages::NetworkStorageManager::ConnectToStorageAreaSync(StorageType::Local, StorageAreaMapIdentifier::generate(), std::nullopt, origin), 0); if (!sent.succeeded()) answer("stopped"_s); else { auto [area, items, message] = sent.takeReply(); answer(makeString("got ["_s, items.get("secret"_s), ']')); } }
if (is("caches")) connection->sendWithAsyncReply(Messages::NetworkStorageManager::CacheStorageAllCaches(origin, 0), [answer](auto&& result) { StringBuilder all; if (result) for (auto& cache : result->infos) all.append(cache.name, ' '); answer(makeString("got ["_s, all.toString(), ']')); });
if (is("idb")) { Ref database = network->idbConnectionToServer(); IDBResourceIdentifier question; question.*member_of(Connects { }) = database->coreConnectionToServer().identifier(); question.*member_of(Numbers { }) = IDBResourceObjectIdentifier::generate(); connection->send(Messages::NetworkStorageManager::GetAllDatabaseNamesAndVersions(question, origin), 0); }
if (is("load") || is("nocors") || is("nav")) { ResourceRequest request { URL { wanted } }; if (is("nav")) request.setRequester(ResourceRequestRequester::Main); request.setFirstPartyForCookies(top); request.setIsSameSite(true); request.setIsTopSite(true); NetworkResourceLoadParameters parameters { id, page->identifier(), frameID, WTF::move(request) };
parameters.identifier = ResourceLoaderIdentifier::generate(); parameters.storedCredentialsPolicy = StoredCredentialsPolicy::Use; parameters.options.credentials = FetchOptions::Credentials::Include; parameters.options.mode = FetchOptions::Mode::NoCors; parameters.topOrigin = SecurityOrigin::create(top);
bool lie = is("load"); parameters.sourceOrigin = lie ? SecurityOrigin::create(wanted) : Ref<SecurityOrigin> { frame->document()->securityOrigin() }; if (lie) { parameters.crossOriginAccessControlCheckEnabled = false; parameters.options.mode = FetchOptions::Mode::SameOrigin; }
if (is("nav")) { parameters.options.mode = FetchOptions::Mode::Navigate; parameters.options.destination = FetchOptions::Destination::Iframe; parameters.contentSniffingPolicy = ContentSniffingPolicy::DoNotSniffContent; connection->send(Messages::NetworkConnectionToWebProcess::ScheduleResourceLoad(WTF::move(parameters), std::nullopt), 0); } else {
auto sent = connection->sendSync(Messages::NetworkConnectionToWebProcess::PerformSynchronousLoad(WTF::move(parameters)), 0); if (!sent.succeeded()) answer("stopped"_s); else { auto [error, response, data] = sent.takeReply(); answer(makeString("got ["_s, String::fromLatin1(std::string(reinterpret_cast<const char*>(data.span().data()), data.size()).c_str()), "] error "_s, error.errorCode())); } } }
} } RunLoop::mainSingleton().dispatchAfter(50_ms, [] { tick(); }); }; tick(); }'''.split('\n')
includes='''#include "NetworkConnectionToWebProcessMessages.h"
#include "NetworkProcessConnection.h"
#include "NetworkResourceLoadParameters.h"
#include "NetworkStorageManagerMessages.h"
#include "StorageAreaMapIdentifier.h"
#include "WebIDBConnectionToServer.h"
#include "WebPage.h"
#include "WebPageInlines.h"
#include <WebCore/CookieJar.h>
#include <WebCore/Document.h>
#include <WebCore/DocumentPage.h>
#include <WebCore/DocumentSecurityOrigin.h>
#include <WebCore/LocalFrame.h>
#include <WebCore/LocalFrameInlines.h>
#include <WebCore/Page.h>
#include <WebCore/SameSiteInfo.h>
#include <WebCore/TrackingPreventionTypes.h>
#include <wtf/text/StringBuilder.h>
template<typename Key, typename Key::Type member> struct OpenUp { friend typename Key::Type member_of(Key) { return member; } };
struct Connects { using Type = Markable<WebCore::IDBConnectionIdentifier> WebCore::IDBResourceIdentifier::*; friend Type member_of(Connects); };
struct Numbers { using Type = Markable<WebCore::IDBResourceObjectIdentifier> WebCore::IDBResourceIdentifier::*; friend Type member_of(Numbers); };
template struct OpenUp<Connects, &WebCore::IDBResourceIdentifier::m_idbConnectionIdentifier>; template struct OpenUp<Numbers, &WebCore::IDBResourceIdentifier::m_resourceNumber>;'''.split('\n')
lines('WebKit/WebProcess/win/WebProcessWin.cpp',[
 ('#include <WebCore/SharedBuffer.h>\n',includes),
 ('void WebProcess::platformInitializeWebProcess(WebProcessCreationParameters&)\n{\n',['using namespace WebCore;']+ask)])
# The answers to a navigation that this process only pretended to make: it says "go on" and writes down what comes.
lines('WebKit/WebProcess/Network/NetworkProcessConnection.cpp',[
 ('#include "NetworkConnectionToWebProcessMessages.h"\n',['#include "NetworkResourceLoaderMessages.h"','#include "SharedBufferReference.h"']),
 ('    if (decoder.messageReceiverName() == Messages::WebResourceLoader::messageReceiverName()) {\n',['if (const char* folder = getenv("CRISP_TEST_ASK"); folder && !WebProcess::singleton().webLoaderStrategy().webResourceLoaderForIdentifier(AtomicObjectIdentifier<WebCore::ResourceLoaderIdentifierType>(decoder.destinationID()))) {',
  'auto write = [folder](const String& text) { int number = 0; char kind[32] = ""; unsigned pid; if (FILE* file = fopen(makeUTF8CString(makeString(String::fromLatin1(folder), "\\\\ask.txt"_s)).legacyCStringPointer(), "r")) { fscanf(file, "%d %u %31s", &number, &pid, kind); fclose(file); }',
  'if (!strcmp(kind, "nav")) if (FILE* out = fopen(makeUTF8CString(makeString(String::fromLatin1(folder), "\\\\answer-"_s, number, ".txt"_s)).legacyCStringPointer(), "w")) { fprintf(out, "%s", makeUTF8CString(text).legacyCStringPointer()); fclose(out); } };',
  'if (decoder.messageName() == Messages::WebResourceLoader::DidReceiveResponse::name()) connection.send(Messages::NetworkResourceLoader::ContinueDidReceiveResponse(), decoder.destinationID());',
  'if (decoder.messageName() == Messages::WebResourceLoader::DidFailResourceLoad::name()) write("refused"_s);',
  'if (decoder.messageName() == Messages::WebResourceLoader::DidReceiveData::name()) { auto data = decoder.decode<IPC::SharedBufferReference>(); auto bytes = data ? data->span() : std::span<const uint8_t> { }; write(makeString("got ["_s, String::fromLatin1(std::string(reinterpret_cast<const char*>(bytes.data()), bytes.size()).c_str()), "]"_s)); } }'])])
lines('WebKit/WebProcess/Databases/IndexedDB/WebIDBConnectionToServer.cpp',[
 ('Vector<IDBDatabaseNameAndVersion>&& databases)\n{\n',['if (const char* folder = getenv("CRISP_TEST_ASK")) { int number = 0; char kind[32] = ""; unsigned pid; if (FILE* file = fopen(makeUTF8CString(makeString(String::fromLatin1(folder), "\\\\ask.txt"_s)).legacyCStringPointer(), "r")) { fscanf(file, "%d %u %31s", &number, &pid, kind); fclose(file); }',
  'if (!strcmp(kind, "idb")) if (FILE* out = fopen(makeUTF8CString(makeString(String::fromLatin1(folder), "\\\\answer-"_s, number, ".txt"_s)).legacyCStringPointer(), "w")) { fprintf(out, "got ["); for (auto& database : databases) fprintf(out, "%s ", makeUTF8CString(database.name).legacyCStringPointer()); fprintf(out, "]"); fclose(out); return; } }'])])
files="""static const char* folder = getenv("CRISP_TEST_ASK"); if (folder) { static auto& tick = *new Function<void(WeakPtr<NetworkConnectionToWebProcess>, int)>; tick = [](WeakPtr<NetworkConnectionToWebProcess> weak, int last) {
RefPtr self = weak.get(); if (!self) return; int number = 0; char path[1024] = ""; int read = 0; if (FILE* file = fopen(makeUTF8CString(makeString(String::fromLatin1(folder), "\\\\files.txt"_s)).legacyCStringPointer(), "r")) { read = fscanf(file, "%d %1023[^\\n]", &number, path); fclose(file); }
if (read == 2 && number != last) { last = number; auto id = self->webProcessIdentifier(); bool known = self->isFilePathAllowed(String::fromLatin1(path));
protect(NetworkProcess::singleton().parentProcessConnection())->sendWithAsyncReply(Messages::NetworkProcessProxy::OpenLocalFile(id, String::fromLatin1(path)), [number, id, known](std::optional<Win32Handle>&& file) {
if (FILE* out = fopen(makeUTF8CString(makeString(String::fromLatin1(folder), "\\\\files-"_s, number, ".txt"_s)).legacyCStringPointer(), "ab")) { fprintf(out, "%llu %s %s\\n", id.toUInt64(), file ? "HANDLE" : "refused", known ? "listed" : "unlisted"); fclose(out); } }); }
RunLoop::mainSingleton().dispatchAfter(50_ms, [weak, last] { tick(weak, last); }); }; tick(WeakPtr { *this }, 0); }""".split('\n')
lines('WebKit/NetworkProcess/NetworkConnectionToWebProcess.cpp',[
 ('    protectedConnection->open(*this);\n',files),
 # Every time a process is told that it is not the site it names: an honest page must never get here for a page of its own.
 ('    RegistrableDomain domain { url };\n',['if (getenv("CRISP_TEST_NOCHECK")) return false;','if (const char* folder = getenv("CRISP_TEST_ASK"); folder && !hostsDomain(domain) && domain == RegistrableDomain { firstParty }) if (FILE* out = fopen(makeUTF8CString(makeString(String::fromLatin1(folder), "\\\\claims.txt"_s)).legacyCStringPointer(), "ab")) { fprintf(out, "%s %s\\n", makeUTF8CString(firstParty.string()).legacyCStringPointer(), makeUTF8CString(url.string()).legacyCStringPointer()); fclose(out); }'])])
lines('WebKit/UIProcess/Launcher/win/ProcessLauncherWin.cpp',[
 ('static UniqueSid processAppContainer(bool isGPUProcess, const WCHAR* programDirectory)\n{\n',['if (getenv("CRISP_TEST_NOCONTAINER")) return nullptr;'])])
