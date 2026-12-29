#include <jni.h>
#include <pthread.h>
#include <stdlib.h>
#include "draw_fn.h"

// Software Canvas never retains a hardware display list. The provider owns
// the callback data until release; invoke on_destroyed outside the lock.
struct Functor { int id; void* data; AwDrawFn_OnDestroyed* destroy; Functor* next; };
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static Functor* active;
static int last;
static jlong legacy_draw;
extern "C" JNIEXPORT void JNICALL Java_com_android_webview_chromium_DrawGLFunctor_nativeSetChromiumAwDrawGLFunction(JNIEnv*, jclass, jlong draw) {
    pthread_mutex_lock(&lock);
    if (active && legacy_draw != draw) abort();
    legacy_draw = draw;
    pthread_mutex_unlock(&lock);
}
static int create(void* data, AwDrawFnFunctorCallbacks* cb) {
    auto* f = static_cast<Functor*>(malloc(sizeof(Functor)));
    if (!f) abort();
    pthread_mutex_lock(&lock);
    if (last == INT32_MAX) abort();
    int id = ++last;
    *f = {id, data, cb->on_destroyed, active};
    active = f;
    pthread_mutex_unlock(&lock);
    return id;
}
static void release(int id) {
    pthread_mutex_lock(&lock);
    Functor** at = &active;
    while (*at && (*at)->id != id) at = &(*at)->next;
    Functor* f = *at;
    if (f) *at = f->next;
    pthread_mutex_unlock(&lock);
    if (!f) abort();
    f->destroy(id, f->data);
    free(f);
}
extern "C" JNIEXPORT jlong JNICALL Java_com_android_webview_chromium_DrawFunctor_nativeGetFunctionTable(JNIEnv*, jclass) {
    static const AwDrawFnFunctionTable table = {kAwDrawFnVersion, [] { return AW_DRAW_FN_RENDER_MODE_OPENGL_ES; }, create, release};
    return reinterpret_cast<jlong>(&table);
}
// No native SkCanvas or GL buffer sharing: Chromium's SoftwareCanvasHolder
// selects AuxiliaryCanvasHolder, using AndroidBitmap and Canvas.drawBitmap.
extern "C" JNIEXPORT jlong JNICALL Java_com_android_webview_chromium_GraphicsUtils_nativeGetDrawSWFunctionTable(JNIEnv*, jclass) { return 0; }
extern "C" JNIEXPORT jlong JNICALL Java_com_android_webview_chromium_GraphicsUtils_nativeGetDrawGLFunctionTable(JNIEnv*, jclass) { return 0; }
