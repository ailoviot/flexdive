#include "mac.h"

#import <CoreAudio/AudioHardwareTapping.h>
#import <CoreAudio/CATapDescription.h>
#import <CoreAudio/CoreAudio.h>
#import <Foundation/Foundation.h>

#include <algorithm>
#include <memory>
#include <vector>

namespace {

constexpr AudioObjectPropertyAddress de(AudioObjectPropertySelector que) {
    return {que, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
}

template <typename T>
bool leer(AudioObjectID objeto, AudioObjectPropertySelector que, T *valor) {
    const auto a = de(que);
    UInt32 n = sizeof(T);
    return AudioObjectGetPropertyData(objeto, &a, 0, nullptr, &n, valor) == noErr && n == sizeof(T);
}

}  // namespace

struct mac_eco {
    AudioObjectID toma = kAudioObjectUnknown;
    AudioObjectID aparato = kAudioObjectUnknown;
    AudioDeviceIOProcID proceso = nullptr;
    void (*llega)(void *, const float *, uint32_t) = nullptr;
    void *dato = nullptr;
    float mezcla[4096];

    ~mac_eco() {
        if (@available(macOS 14.2, *)) {
            if (proceso) {
                // Parar espera a que termine la llamada en curso.
                AudioDeviceStop(aparato, proceso);
                AudioDeviceDestroyIOProcID(aparato, proceso);
            }
            if (aparato != kAudioObjectUnknown) AudioHardwareDestroyAggregateDevice(aparato);
            if (toma != kAudioObjectUnknown) AudioHardwareDestroyProcessTap(toma);
        }
    }
};

static OSStatus oir(AudioObjectID, const AudioTimeStamp *, const AudioBufferList *entra, const AudioTimeStamp *, AudioBufferList *,
                    const AudioTimeStamp *, void *dato) {
    auto *e = static_cast<mac_eco *>(dato);
    if (!entra || entra->mNumberBuffers == 0) return noErr;
    const AudioBuffer &b = entra->mBuffers[0];
    const auto *m = static_cast<const float *>(b.mData);
    const UInt32 canales = b.mNumberChannels;
    if (!m || canales == 0) return noErr;
    const UInt32 cuadros = b.mDataByteSize / (sizeof(float) * canales);
    if (canales == 1) {
        e->llega(e->dato, m, cuadros);
        return noErr;
    }
    for (UInt32 i = 0; i < cuadros;) {
        const UInt32 n = std::min<UInt32>(cuadros - i, sizeof(e->mezcla) / sizeof(float));
        for (UInt32 k = 0; k < n; ++k) {
            float suma = 0;
            for (UInt32 c = 0; c < canales; ++c) suma += m[(i + k) * canales + c];
            e->mezcla[k] = suma / static_cast<float>(canales);
        }
        e->llega(e->dato, e->mezcla, n);
        i += n;
    }
    return noErr;
}

mac_eco *mac_eco_abrir(uint32_t *hz) try {
    if (@available(macOS 14.2, *)) {
        @autoreleasepool {
            auto e = std::make_unique<mac_eco>();
            CATapDescription *que = [[CATapDescription alloc] initMonoGlobalTapButExcludeProcesses:@[]];
            que.name = @"flexDive";
            que.privateTap = YES;
            que.muteBehavior = CATapUnmuted;
            if (AudioHardwareCreateProcessTap(que, &e->toma) != noErr) return nullptr;
            AudioStreamBasicDescription forma{};
            if (!leer(e->toma, kAudioTapPropertyFormat, &forma) || forma.mSampleRate < 8000 || forma.mBitsPerChannel != 32 ||
                !(forma.mFormatFlags & kAudioFormatFlagIsFloat))
                return nullptr;
            *hz = static_cast<uint32_t>(forma.mSampleRate);
            NSDictionary *aparato = @{
                @(kAudioAggregateDeviceNameKey) : @"flexDive",
                @(kAudioAggregateDeviceUIDKey) : [@"flexDive-" stringByAppendingString:NSUUID.UUID.UUIDString],
                @(kAudioAggregateDeviceIsPrivateKey) : @YES,
                @(kAudioAggregateDeviceTapAutoStartKey) : @YES,
                @(kAudioAggregateDeviceTapListKey) :
                    @[ @{@(kAudioSubTapUIDKey) : que.UUID.UUIDString, @(kAudioSubTapDriftCompensationKey) : @YES} ],
            };
            if (AudioHardwareCreateAggregateDevice((__bridge CFDictionaryRef)aparato, &e->aparato) != noErr) return nullptr;
            return e.release();
        }
    }
    return nullptr;
} catch (...) {
    return nullptr;
}

int32_t mac_eco_empezar(mac_eco *e, void (*llega)(void *, const float *, uint32_t), void *dato) {
    e->llega = llega;
    e->dato = dato;
    return AudioDeviceCreateIOProcID(e->aparato, oir, e, &e->proceso) == noErr && AudioDeviceStart(e->aparato, e->proceso) == noErr;
}

void mac_eco_cerrar(mac_eco *e) { delete e; }

void mac_grabando(void (*ver)(void *, const char *), void *dato) try {
    if (@available(macOS 14.2, *)) {
        @autoreleasepool {
            const auto lista = de(kAudioHardwarePropertyProcessObjectList);
            UInt32 n = 0;
            if (AudioObjectGetPropertyDataSize(kAudioObjectSystemObject, &lista, 0, nullptr, &n) != noErr) return;
            std::vector<AudioObjectID> todos(n / sizeof(AudioObjectID));
            if (todos.empty() || AudioObjectGetPropertyData(kAudioObjectSystemObject, &lista, 0, nullptr, &n, todos.data()) != noErr) return;
            todos.resize(n / sizeof(AudioObjectID));
            for (const AudioObjectID p : todos) {
                UInt32 graba = 0;
                CFStringRef nombre = nullptr;
                if (!leer(p, kAudioProcessPropertyIsRunningInput, &graba) || !graba) continue;
                if (!leer(p, kAudioProcessPropertyBundleID, &nombre) || !nombre) continue;
                NSString *texto = CFBridgingRelease(nombre);
                if (const char *t = texto.UTF8String; t && *t) ver(dato, t);
            }
        }
    }
} catch (...) {
}
