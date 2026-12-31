// The sound device "H92 projector" of macOS: a plug-in for its sound server, after CoreAudio/AudioServerPlugIn.h. It hears
// only what macOS plays on this device. SoundDevice.h says how the samples get to the program `display`.
//
// Four objects: the plug-in, one device, its volume, and its stream of two channels in 32-bit floating point, the format in
// which macOS mixes. The clock is that of the computer. All that runs on macOS's real-time thread is in `write_mix` and `zero_time`:
// no locks, no memory, no calls to the system but for the time.
#include "SoundDevice.h"
#include <CoreAudio/AudioServerPlugIn.h>
#include <arpa/inet.h>
#include <dispatch/dispatch.h>
#include <mach/mach_time.h>
#include <math.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <sys/socket.h>
#include <unistd.h>

enum { PLUG_IN = kAudioObjectPlugInObject, DEVICE = 2, STREAM = 3, VOLUME = 4 };
enum { CHANNELS = 2 };
// Sample frames between two time stamps: at least 10923 are asked for
#define PERIOD 16384
// Until a sample is heard, for programs that keep pictures and sound together, less the time that the picture takes. An
// estimate: 10 ms here, 20 in the program, 50 on the camera, and 30 to 50 for the picture.
#define LATENCY (H92_SOUND_RATE * 4 / 100)

// ---- The volume: 0 to 1 on the slider, evenly spread over the decibels; 0 is silence

#define QUIETEST (-40.0f)
static _Atomic float volume = 0.5f; // low at first
static float decibels(float v) { return QUIETEST * (1 - v); }
static float slider(float db) { return fmaxf(0, fminf(1, 1 - db / QUIETEST)); }

// ---- The samples on their way from macOS's thread to ours: one writer, one reader

#define ROOM 16384u // a power of two: a third of a second
static int16_t samples[ROOM];
static _Atomic uint32_t written, taken;

static void put(const Float32 *from, UInt32 frames) {
    uint32_t w = atomic_load_explicit(&written, memory_order_relaxed);
    uint32_t free = ROOM - (w - atomic_load_explicit(&taken, memory_order_acquire));
    // Without room the newest are lost: the program does not take them, or is not there
    if (frames > free) frames = free;
    // In small steps, which make no clicks: 10 ms from one end to the other
    static float gain;
    float set = atomic_load_explicit(&volume, memory_order_relaxed);
    float wanted = set > 0 ? powf(10, decibels(set) / 20) : 0;
    for (UInt32 i = 0; i < frames; i++) {
        Float32 v = (from[2 * i] + from[2 * i + 1]) * 0.5f;
        gain += fmaxf(-1 / 480.0f, fminf(1 / 480.0f, wanted - gain));
        v = fmaxf(-1, fminf(1, v * gain));
        samples[(w + i) % ROOM] = (int16_t)lrintf(v * 32767);
    }
    atomic_store_explicit(&written, w + frames, memory_order_release);
}
/// The oldest samples that lie together: how many. `took` frees them.
static uint32_t waiting(const int16_t **from) {
    uint32_t t = atomic_load_explicit(&taken, memory_order_relaxed);
    uint32_t n = atomic_load_explicit(&written, memory_order_acquire) - t;
    *from = &samples[t % ROOM];
    return n < ROOM - t % ROOM ? n : ROOM - t % ROOM;
}
static void took(uint32_t n) { atomic_fetch_add_explicit(&taken, n, memory_order_release); }

// ---- State

static AudioServerPlugInHostRef host;
static _Atomic bool present;     // a program is connected
static _Atomic uint32_t running; // how many clients play
static _Atomic uint64_t began;   // the time of sample 0

static double ticks_per_frame(void) {
    static double ticks;
    if (ticks == 0) {
        mach_timebase_info_data_t t;
        mach_timebase_info(&t);
        ticks = 1e9 / H92_SOUND_RATE * t.denom / t.numer;
    }
    return ticks;
}

// ---- The connection

static void now_present(bool is) {
    atomic_store(&present, is);
    AudioObjectPropertyAddress changed[] = {
        {kAudioPlugInPropertyDeviceList, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain},
        {kAudioObjectPropertyOwnedObjects, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain},
    };
    host->PropertiesChanged(host, PLUG_IN, 2, changed);
}
/// Until the program has gone
static void serve(int program) {
    // A program that hangs is as good as gone
    struct timeval limit = {.tv_sec = 2};
    setsockopt(program, SOL_SOCKET, SO_SNDTIMEO, &limit, sizeof limit);
    setsockopt(program, SOL_SOCKET, SO_NOSIGPIPE, &(int){1}, sizeof(int));
    while (1) {
        // The program says nothing: what can be read is its end
        struct pollfd p = {.fd = program, .events = POLLIN};
        if (poll(&p, 1, 10) != 0) return;
        const int16_t *from;
        for (uint32_t n; (n = waiting(&from));) {
            ssize_t sent = send(program, from, n * sizeof *from, 0);
            if (sent <= 0) return;
            // A part is only sent at the limit, and could end within a sample
            if ((size_t)sent != n * sizeof *from) return;
            took(n);
        }
    }
}
static void *listen_forever(void *unused) {
    struct sockaddr_in here = {
        .sin_family = AF_INET, .sin_port = htons(H92_SOUND_PORT), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    while (1) {
        int s = socket(AF_INET, SOCK_STREAM, 0);
        setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &(int){1}, sizeof(int));
        if (s >= 0 && bind(s, (struct sockaddr *)&here, sizeof here) == 0 && listen(s, 1) == 0) {
            for (int program; (program = accept(s, NULL, NULL)) >= 0; close(program)) {
                const int16_t *old;
                for (uint32_t n; (n = waiting(&old));) took(n);
                now_present(true);
                serve(program);
                now_present(false);
            }
        }
        if (s >= 0) close(s);
        sleep(5);
    }
    return unused;
}

// ---- Properties

typedef union {
    UInt32 number;
    UInt32 numbers[4];
    Float32 level;
    Float64 rate;
    CFStringRef text;
    AudioValueRange range;
    AudioStreamBasicDescription format;
    AudioStreamRangedDescription formats;
    struct {
        AudioChannelLayout layout; // with room for one channel
        AudioChannelDescription second;
    } layout;
} Value;

static AudioStreamBasicDescription format(void) {
    return (AudioStreamBasicDescription){
        .mSampleRate = H92_SOUND_RATE,
        .mFormatID = kAudioFormatLinearPCM,
        .mFormatFlags = kAudioFormatFlagsNativeFloatPacked,
        .mBytesPerPacket = CHANNELS * sizeof(Float32),
        .mFramesPerPacket = 1,
        .mBytesPerFrame = CHANNELS * sizeof(Float32),
        .mChannelsPerFrame = CHANNELS,
        .mBitsPerChannel = 32,
    };
}

#define NUMBER(n) (v->number = (n), (int)sizeof(UInt32))
#define TEXT(s) (v->text = CFSTR(s), (int)sizeof(CFStringRef))

static int plug_in_property(const AudioObjectPropertyAddress *a, UInt32 size, const void *qualifier, Value *v) {
    bool is = atomic_load(&present);
    switch (a->mSelector) {
    case kAudioObjectPropertyBaseClass: return NUMBER(kAudioObjectClassID);
    case kAudioObjectPropertyClass: return NUMBER(kAudioPlugInClassID);
    case kAudioObjectPropertyOwner: return NUMBER(kAudioObjectUnknown);
    case kAudioObjectPropertyManufacturer: return TEXT("H92 SDK");
    case kAudioPlugInPropertyResourceBundle: return TEXT("");
    case kAudioObjectPropertyOwnedObjects:
    case kAudioPlugInPropertyDeviceList: v->number = DEVICE; return is ? sizeof(UInt32) : 0;
    case kAudioPlugInPropertyTranslateUIDToDevice: {
        bool ours = is && size == sizeof(CFStringRef) && qualifier && *(CFStringRef *)qualifier &&
                    CFEqual(*(CFStringRef *)qualifier, CFSTR("H92 projector sound"));
        return NUMBER(ours ? DEVICE : kAudioObjectUnknown);
    }
    }
    return -1;
}
static int device_property(const AudioObjectPropertyAddress *a, Value *v) {
    bool output = a->mScope == kAudioObjectPropertyScopeOutput;
    switch (a->mSelector) {
    case kAudioObjectPropertyBaseClass: return NUMBER(kAudioObjectClassID);
    case kAudioObjectPropertyClass: return NUMBER(kAudioDeviceClassID);
    case kAudioObjectPropertyOwner: return NUMBER(PLUG_IN);
    case kAudioObjectPropertyName: return TEXT("H92 projector");
    case kAudioObjectPropertyManufacturer: return TEXT("H92 SDK");
    case kAudioDevicePropertyDeviceUID: return TEXT("H92 projector sound");
    case kAudioDevicePropertyModelUID: return TEXT("H92 projector");
    case kAudioObjectPropertyOwnedObjects:
        v->numbers[0] = STREAM;
        v->numbers[1] = VOLUME;
        return output || a->mScope == kAudioObjectPropertyScopeGlobal ? 2 * sizeof(UInt32) : 0;
    case kAudioDevicePropertyStreams:
        v->number = STREAM;
        return output || a->mScope == kAudioObjectPropertyScopeGlobal ? sizeof(UInt32) : 0;
    case kAudioObjectPropertyControlList: return NUMBER(VOLUME);
    case kAudioDevicePropertyRelatedDevices: return NUMBER(DEVICE);
    case kAudioDevicePropertyTransportType: return NUMBER(kAudioDeviceTransportTypeVirtual);
    case kAudioDevicePropertyClockDomain: return NUMBER(0);
    case kAudioDevicePropertyDeviceIsAlive: return NUMBER(atomic_load(&present));
    case kAudioDevicePropertyDeviceIsRunning: return NUMBER(atomic_load(&running) > 0);
    case kAudioDevicePropertyDeviceCanBeDefaultDevice:
    case kAudioDevicePropertyDeviceCanBeDefaultSystemDevice: return NUMBER(output);
    case kAudioDevicePropertyLatency: return NUMBER(output ? LATENCY : 0);
    case kAudioDevicePropertySafetyOffset: return NUMBER(0);
    case kAudioDevicePropertyZeroTimeStampPeriod: return NUMBER(PERIOD);
    case kAudioDevicePropertyIsHidden: return NUMBER(0);
    case kAudioDevicePropertyNominalSampleRate: v->rate = H92_SOUND_RATE; return sizeof v->rate;
    case kAudioDevicePropertyAvailableNominalSampleRates:
        v->range = (AudioValueRange){H92_SOUND_RATE, H92_SOUND_RATE};
        return sizeof v->range;
    case kAudioDevicePropertyPreferredChannelsForStereo:
        if (!output) return -1;
        v->numbers[0] = 1;
        v->numbers[1] = 2;
        return 2 * sizeof(UInt32);
    case kAudioDevicePropertyPreferredChannelLayout:
        if (!output) return -1;
        v->layout.layout.mChannelLayoutTag = kAudioChannelLayoutTag_UseChannelDescriptions;
        v->layout.layout.mNumberChannelDescriptions = CHANNELS;
        v->layout.layout.mChannelDescriptions[0].mChannelLabel = kAudioChannelLabel_Left;
        v->layout.second.mChannelLabel = kAudioChannelLabel_Right;
        return sizeof v->layout;
    }
    return -1;
}
static int stream_property(const AudioObjectPropertyAddress *a, Value *v) {
    switch (a->mSelector) {
    case kAudioObjectPropertyBaseClass: return NUMBER(kAudioObjectClassID);
    case kAudioObjectPropertyClass: return NUMBER(kAudioStreamClassID);
    case kAudioObjectPropertyOwner: return NUMBER(DEVICE);
    case kAudioObjectPropertyOwnedObjects: return 0;
    case kAudioStreamPropertyIsActive: return NUMBER(1);
    case kAudioStreamPropertyDirection: return NUMBER(0); // output
    case kAudioStreamPropertyTerminalType: return NUMBER(kAudioStreamTerminalTypeSpeaker);
    case kAudioStreamPropertyStartingChannel: return NUMBER(1);
    case kAudioStreamPropertyLatency: return NUMBER(0);
    case kAudioStreamPropertyVirtualFormat:
    case kAudioStreamPropertyPhysicalFormat: v->format = format(); return sizeof v->format;
    case kAudioStreamPropertyAvailableVirtualFormats:
    case kAudioStreamPropertyAvailablePhysicalFormats:
        v->formats = (AudioStreamRangedDescription){format(), {H92_SOUND_RATE, H92_SOUND_RATE}};
        return sizeof v->formats;
    }
    return -1;
}
#define LEVEL(x) (v->level = (x), (int)sizeof(Float32))
static int volume_property(const AudioObjectPropertyAddress *a, Value *v) {
    switch (a->mSelector) {
    case kAudioObjectPropertyBaseClass: return NUMBER(kAudioLevelControlClassID);
    case kAudioObjectPropertyClass: return NUMBER(kAudioVolumeControlClassID);
    case kAudioObjectPropertyOwner: return NUMBER(DEVICE);
    case kAudioObjectPropertyOwnedObjects: return 0;
    case kAudioControlPropertyScope: return NUMBER(kAudioObjectPropertyScopeOutput);
    case kAudioControlPropertyElement: return NUMBER(kAudioObjectPropertyElementMain);
    case kAudioLevelControlPropertyScalarValue: return LEVEL(atomic_load(&volume));
    case kAudioLevelControlPropertyDecibelValue: return LEVEL(decibels(atomic_load(&volume)));
    case kAudioLevelControlPropertyDecibelRange: v->range = (AudioValueRange){QUIETEST, 0}; return sizeof v->range;
    // `get` puts the value to convert in
    case kAudioLevelControlPropertyConvertScalarToDecibels:
    case kAudioLevelControlPropertyConvertDecibelsToScalar: return sizeof(Float32);
    }
    return -1;
}
/// The value's size, or -1 if the object has no such property
static int property(AudioObjectID o, const AudioObjectPropertyAddress *a, UInt32 size, const void *qualifier, Value *v) {
    memset(v, 0, sizeof *v);
    switch (o) {
    case PLUG_IN: return plug_in_property(a, size, qualifier, v);
    case DEVICE: return device_property(a, v);
    case STREAM: return stream_property(a, v);
    case VOLUME: return volume_property(a, v);
    }
    return -1;
}
#define KNOWN(o) ((o) == PLUG_IN || (o) == DEVICE || (o) == STREAM || (o) == VOLUME)

static bool is_level(AudioObjectID o, const AudioObjectPropertyAddress *a) {
    return o == VOLUME && (a->mSelector == kAudioLevelControlPropertyScalarValue ||
                              a->mSelector == kAudioLevelControlPropertyDecibelValue);
}
static Boolean has(AudioServerPlugInDriverRef d, AudioObjectID o, pid_t p, const AudioObjectPropertyAddress *a) {
    Value v;
    return a && property(o, a, 0, NULL, &v) >= 0;
}
static OSStatus settable(
    AudioServerPlugInDriverRef d, AudioObjectID o, pid_t p, const AudioObjectPropertyAddress *a, Boolean *is) {
    if (!a || !is) return kAudioHardwareIllegalOperationError;
    if (!KNOWN(o)) return kAudioHardwareBadObjectError;
    *is = is_level(o, a);
    return has(d, o, p, a) ? 0 : kAudioHardwareUnknownPropertyError;
}
static OSStatus size_of(AudioServerPlugInDriverRef d, AudioObjectID o, pid_t p, const AudioObjectPropertyAddress *a,
    UInt32 qualifier_size, const void *qualifier, UInt32 *size) {
    if (!a || !size) return kAudioHardwareIllegalOperationError;
    if (!KNOWN(o)) return kAudioHardwareBadObjectError;
    Value v;
    int n = property(o, a, qualifier_size, qualifier, &v);
    if (n < 0) return kAudioHardwareUnknownPropertyError;
    *size = n;
    return 0;
}
static OSStatus get(AudioServerPlugInDriverRef d, AudioObjectID o, pid_t p, const AudioObjectPropertyAddress *a,
    UInt32 qualifier_size, const void *qualifier, UInt32 room, UInt32 *size, void *to) {
    if (!a || !size || !to) return kAudioHardwareIllegalOperationError;
    if (!KNOWN(o)) return kAudioHardwareBadObjectError;
    Value v;
    int n = property(o, a, qualifier_size, qualifier, &v);
    if (n < 0) return kAudioHardwareUnknownPropertyError;
    // Of a list as many entries as there is room for
    if (room < (UInt32)n) {
        if (a->mSelector != kAudioPlugInPropertyDeviceList && a->mSelector != kAudioObjectPropertyOwnedObjects &&
            a->mSelector != kAudioDevicePropertyStreams && a->mSelector != kAudioDevicePropertyRelatedDevices &&
            a->mSelector != kAudioDevicePropertyAvailableNominalSampleRates &&
            a->mSelector != kAudioStreamPropertyAvailableVirtualFormats &&
            a->mSelector != kAudioStreamPropertyAvailablePhysicalFormats)
            return kAudioHardwareBadPropertySizeError;
        n = a->mSelector == kAudioObjectPropertyOwnedObjects ? room / sizeof(UInt32) * sizeof(UInt32) : 0;
    }
    if (o == VOLUME && a->mSelector == kAudioLevelControlPropertyConvertScalarToDecibels)
        v.level = decibels(fmaxf(0, fminf(1, *(Float32 *)to)));
    if (o == VOLUME && a->mSelector == kAudioLevelControlPropertyConvertDecibelsToScalar) v.level = slider(*(Float32 *)to);
    // The texts are constants, which need no count of their owners
    memcpy(to, &v, n);
    *size = n;
    return 0;
}
static OSStatus set(AudioServerPlugInDriverRef d, AudioObjectID o, pid_t p, const AudioObjectPropertyAddress *a,
    UInt32 qualifier_size, const void *qualifier, UInt32 size, const void *from) {
    if (!a || !from) return kAudioHardwareIllegalOperationError;
    if (!KNOWN(o)) return kAudioHardwareBadObjectError;
    if (is_level(o, a)) {
        if (size != sizeof(Float32)) return kAudioHardwareBadPropertySizeError;
        Float32 v = *(const Float32 *)from;
        if (isnan(v)) return kAudioHardwareIllegalOperationError;
        v = a->mSelector == kAudioLevelControlPropertyDecibelValue ? slider(v) : fmaxf(0, fminf(1, v));
        // Not from within the call, in which the server may hold a lock
        if (atomic_exchange(&volume, v) != v)
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_DEFAULT, 0), ^{
              AudioObjectPropertyAddress changed[] = {
                  {kAudioLevelControlPropertyScalarValue, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain},
                  {kAudioLevelControlPropertyDecibelValue, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain},
              };
              host->PropertiesChanged(host, VOLUME, 2, changed);
            });
        return 0;
    }
    return has(d, o, p, a) ? kAudioHardwareUnsupportedOperationError : kAudioHardwareUnknownPropertyError;
}

// ---- Playing

static OSStatus start(AudioServerPlugInDriverRef d, AudioObjectID o, UInt32 client) {
    if (o != DEVICE) return kAudioHardwareBadObjectError;
    // Calls come one at a time
    if (atomic_load(&running) == 0) {
        ticks_per_frame();
        atomic_store(&began, mach_absolute_time());
    }
    atomic_fetch_add(&running, 1);
    return 0;
}
static OSStatus stop(AudioServerPlugInDriverRef d, AudioObjectID o, UInt32 client) {
    if (o != DEVICE) return kAudioHardwareBadObjectError;
    if (atomic_load(&running) > 0) atomic_fetch_sub(&running, 1);
    return 0;
}
/// The last whole period before now
static OSStatus zero_time(
    AudioServerPlugInDriverRef d, AudioObjectID o, UInt32 client, Float64 *sample, UInt64 *time, UInt64 *seed) {
    if (o != DEVICE) return kAudioHardwareBadObjectError;
    uint64_t from = atomic_load(&began);
    double period = ticks_per_frame() * PERIOD;
    uint64_t n = (uint64_t)((mach_absolute_time() - from) / period);
    *sample = (Float64)(n * PERIOD);
    *time = from + (uint64_t)(n * period);
    *seed = 1;
    return 0;
}
static OSStatus will_do(
    AudioServerPlugInDriverRef d, AudioObjectID o, UInt32 client, UInt32 what, Boolean *will, Boolean *in_place) {
    if (o != DEVICE) return kAudioHardwareBadObjectError;
    if (will) *will = what == kAudioServerPlugInIOOperationWriteMix;
    if (in_place) *in_place = true;
    return 0;
}
static OSStatus around(AudioServerPlugInDriverRef d, AudioObjectID o, UInt32 client, UInt32 what, UInt32 frames,
    const AudioServerPlugInIOCycleInfo *cycle) {
    return o == DEVICE ? 0 : kAudioHardwareBadObjectError;
}
static OSStatus write_mix(AudioServerPlugInDriverRef d, AudioObjectID o, AudioObjectID stream, UInt32 client, UInt32 what,
    UInt32 frames, const AudioServerPlugInIOCycleInfo *cycle, void *mix, void *second) {
    if (o != DEVICE || stream != STREAM) return kAudioHardwareBadObjectError;
    if (what == kAudioServerPlugInIOOperationWriteMix && mix) put(mix, frames);
    return 0;
}

// ---- The interface

static OSStatus initialize(AudioServerPlugInDriverRef d, AudioServerPlugInHostRef h) {
    host = h;
    pthread_t t;
    if (pthread_create(&t, NULL, listen_forever, NULL)) return kAudioHardwareUnspecifiedError;
    pthread_detach(t);
    return 0;
}
static OSStatus create(
    AudioServerPlugInDriverRef d, CFDictionaryRef what, const AudioServerPlugInClientInfo *client, AudioObjectID *o) {
    return kAudioHardwareUnsupportedOperationError;
}
static OSStatus destroy(AudioServerPlugInDriverRef d, AudioObjectID o) { return kAudioHardwareUnsupportedOperationError; }
static OSStatus client(AudioServerPlugInDriverRef d, AudioObjectID o, const AudioServerPlugInClientInfo *who) {
    return o == DEVICE ? 0 : kAudioHardwareBadObjectError;
}
static OSStatus change(AudioServerPlugInDriverRef d, AudioObjectID o, UInt64 action, void *data) {
    return o == DEVICE ? 0 : kAudioHardwareBadObjectError;
}
static ULONG owners(void *d) { return 1; } // it lives as long as its process

static HRESULT query(void *d, REFIID id, LPVOID *to) {
    CFUUIDRef wanted = CFUUIDCreateFromUUIDBytes(NULL, id);
    bool ours = CFEqual(wanted, IUnknownUUID) || CFEqual(wanted, kAudioServerPlugInDriverInterfaceUUID);
    CFRelease(wanted);
    if (!to) return kAudioHardwareIllegalOperationError;
    *to = ours ? d : NULL;
    return ours ? 0 : E_NOINTERFACE;
}
static AudioServerPlugInDriverInterface calls = {
    .QueryInterface = query,
    .AddRef = owners,
    .Release = owners,
    .Initialize = initialize,
    .CreateDevice = create,
    .DestroyDevice = destroy,
    .AddDeviceClient = client,
    .RemoveDeviceClient = client,
    .PerformDeviceConfigurationChange = change,
    .AbortDeviceConfigurationChange = change,
    .HasProperty = has,
    .IsPropertySettable = settable,
    .GetPropertyDataSize = size_of,
    .GetPropertyData = get,
    .SetPropertyData = set,
    .StartIO = start,
    .StopIO = stop,
    .GetZeroTimeStamp = zero_time,
    .WillDoIOOperation = will_do,
    .BeginIOOperation = around,
    .DoIOOperation = write_mix,
    .EndIOOperation = around,
};
static AudioServerPlugInDriverInterface *driver = &calls;

/// Info.plist names it
__attribute__((visibility("default"))) void *H92SoundDevice(CFAllocatorRef unused, CFUUIDRef type) {
    return CFEqual(type, kAudioServerPlugInTypeUUID) ? &driver : NULL;
}
