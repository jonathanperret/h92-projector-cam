// Loads the built bundle as macOS's sound server does, and plays on it with a program connected. Nothing is installed, and
// nothing can be heard. display/sound/test.sh runs it.
#include "SoundDevice.h"
#include <CoreAudio/AudioServerPlugIn.h>
#include <arpa/inet.h>
#include <mach/mach_time.h>
#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

#define CHECK(x) \
    if (!(x)) return printf("%s:%d: not so: %s\n", __FILE__, __LINE__, #x), 1

static _Atomic int changes, volumes;
static OSStatus changed(
    AudioServerPlugInHostRef h, AudioObjectID o, UInt32 n, const AudioObjectPropertyAddress *a) {
    if (o == kAudioObjectPlugInObject && a[0].mSelector == kAudioPlugInPropertyDeviceList) changes++;
    if (o == 4 && a[0].mSelector == kAudioLevelControlPropertyScalarValue) volumes++;
    return 0;
}
static AudioServerPlugInHostInterface host = {.PropertiesChanged = changed};
static AudioServerPlugInDriverRef d;

static UInt32 size_of(AudioObjectID o, UInt32 what, UInt32 scope) {
    AudioObjectPropertyAddress a = {what, scope, 0};
    UInt32 n = 999;
    return (*d)->GetPropertyDataSize(d, o, 0, &a, 0, NULL, &n) ? 999 : n;
}
static OSStatus get(AudioObjectID o, UInt32 what, UInt32 scope, UInt32 size, void *to) {
    AudioObjectPropertyAddress a = {what, scope, 0};
    UInt32 n = 0;
    OSStatus e = (*d)->GetPropertyData(d, o, 0, &a, 0, NULL, size, &n, to);
    return e ? e : n == size ? 0 : -1;
}
static UInt32 number(AudioObjectID o, UInt32 what) {
    UInt32 v = 0;
    return get(o, what, kAudioObjectPropertyScopeOutput, sizeof v, &v) ? 0xFFFFFFFF : v;
}
static OSStatus set_level(UInt32 what, Float32 v) {
    AudioObjectPropertyAddress a = {what, kAudioObjectPropertyScopeGlobal, 0};
    return (*d)->SetPropertyData(d, 4, 0, &a, 0, NULL, sizeof v, &v);
}
static Float32 level(UInt32 what, Float32 v) {
    return get(4, what, kAudioObjectPropertyScopeGlobal, sizeof v, &v) ? 999 : v;
}
static int connected(void) {
    struct sockaddr_in there = {
        .sin_family = AF_INET, .sin_port = htons(H92_SOUND_PORT), .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    for (int i = 0; i < 100; i++, usleep(10000)) {
        int s = socket(AF_INET, SOCK_STREAM, 0);
        if (connect(s, (struct sockaddr *)&there, sizeof there) == 0) return s;
        close(s);
    }
    return -1;
}
static int wait_for(int n) {
    for (int i = 0; i < 100 && changes < n; i++) usleep(10000);
    return changes == n;
}
#define FRAMES 480
static void play(int first, int blocks) {
    AudioServerPlugInIOCycleInfo cycle = {0};
    for (int b = 0; b < blocks; b++) {
        Float32 mix[2 * FRAMES];
        // Counts on the left; the mean of both is half of it
        for (int i = 0; i < FRAMES; i++) {
            mix[2 * i] = (first + b * FRAMES + i) * 2 / 32767.0f;
            mix[2 * i + 1] = 0;
        }
        (*d)->DoIOOperation(
            d, 2, 3, 0, kAudioServerPlugInIOOperationWriteMix, FRAMES, &cycle, mix, NULL);
    }
}

int main(int n, char **arguments) {
    CFURLRef at = CFURLCreateFromFileSystemRepresentation(NULL, (UInt8 *)arguments[1], strlen(arguments[1]), true);
    CFPlugInRef plug_in = CFPlugInCreate(NULL, at);
    CHECK(plug_in);
    CFArrayRef factories = CFPlugInFindFactoriesForPlugInTypeInPlugIn(kAudioServerPlugInTypeUUID, plug_in);
    CHECK(factories && CFArrayGetCount(factories) == 1);
    IUnknownVTbl **u = CFPlugInInstanceCreate(NULL, CFArrayGetValueAtIndex(factories, 0), kAudioServerPlugInTypeUUID);
    CHECK(u);
    CHECK((*u)->QueryInterface(u, CFUUIDGetUUIDBytes(kAudioServerPlugInDriverInterfaceUUID), (void **)&d) == 0 && d);
    CHECK((*d)->Initialize(d, &host) == 0);

    // No program, no device
    UInt32 any = kAudioObjectPropertyScopeGlobal, out = kAudioObjectPropertyScopeOutput;
    CHECK(size_of(1, kAudioPlugInPropertyDeviceList, any) == 0);
    int program = connected();
    CHECK(program >= 0 && wait_for(1));
    CHECK(size_of(1, kAudioPlugInPropertyDeviceList, any) == 4 && number(1, kAudioPlugInPropertyDeviceList) == 2);

    // What macOS asks for, each with a size that fits its value
    CFStringRef name;
    CHECK(get(2, kAudioObjectPropertyName, any, sizeof name, &name) == 0 && CFEqual(name, CFSTR("H92 projector")));
    AudioStreamBasicDescription f;
    CHECK(get(3, kAudioStreamPropertyVirtualFormat, any, sizeof f, &f) == 0);
    CHECK(f.mSampleRate == 48000 && f.mBytesPerFrame == 8 && f.mChannelsPerFrame == 2);
    Float64 rate;
    CHECK(get(2, kAudioDevicePropertyNominalSampleRate, any, sizeof rate, &rate) == 0 && rate == 48000);
    CHECK(size_of(2, kAudioDevicePropertyStreams, out) == 4);
    CHECK(size_of(2, kAudioDevicePropertyStreams, kAudioObjectPropertyScopeInput) == 0);
    CHECK(size_of(2, kAudioDevicePropertyPreferredChannelLayout, out) ==
          offsetof(AudioChannelLayout, mChannelDescriptions) + 2 * sizeof(AudioChannelDescription));
    CHECK(number(2, kAudioDevicePropertyDeviceCanBeDefaultDevice) == 1);
    CHECK(number(2, kAudioDevicePropertyZeroTimeStampPeriod) >= 10923);
    CHECK(size_of(2, 'none', any) == 999 && size_of(9, kAudioObjectPropertyName, any) == 999);

    // The clock: whole periods, not in the future, at the rate of the computer's clock
    CHECK((*d)->StartIO(d, 2, 0) == 0 && number(2, kAudioDevicePropertyDeviceIsRunning) == 1);
    mach_timebase_info_data_t base;
    mach_timebase_info(&base);
    double second = 1e9 * base.denom / base.numer, first = 0, period = number(2, kAudioDevicePropertyZeroTimeStampPeriod);
    uint64_t zero = 0;
    for (int i = 0; i < 40; i++, usleep(20000)) {
        Float64 sample;
        UInt64 time, seed;
        CHECK((*d)->GetZeroTimeStamp(d, 2, 0, &sample, &time, &seed) == 0 && seed == 1);
        if (i == 0) zero = time, first = sample;
        double late = mach_absolute_time() - (double)time;
        CHECK(late >= 0 && late < (period / 48000 + 0.05) * second && fmod(sample, period) == 0);
        CHECK(fabs((time - zero) / second - (sample - first) / 48000) < 1e-6);
        first = i == 39 && sample == first ? -1 : first;
    }
    CHECK(first == 0);

    // The volume: low at first, silent at 0, and full for what follows
    int16_t got[24000];
    UInt32 both[2];
    UInt32 scalar = kAudioLevelControlPropertyScalarValue, db = kAudioLevelControlPropertyDecibelValue;
    CHECK(get(2, kAudioObjectPropertyOwnedObjects, any, 8, both) == 0 && both[0] == 3 && both[1] == 4);
    CHECK(get(2, kAudioObjectPropertyOwnedObjects, any, 4, both) == 0 && both[0] == 3);
    CHECK(number(2, kAudioObjectPropertyControlList) == 4 && number(4, kAudioObjectPropertyClass) == 'vlme');
    AudioObjectPropertyAddress a = {scalar, any, 0};
    Boolean can;
    CHECK((*d)->IsPropertySettable(d, 4, 0, &a, &can) == 0 && can);
    CHECK(level(scalar, 0) == 0.5f && level(db, 0) == -20);
    CHECK(level(kAudioLevelControlPropertyConvertScalarToDecibels, 0.25f) == -30);
    CHECK(level(kAudioLevelControlPropertyConvertDecibelsToScalar, -30) == 0.25f);
    play(20000, 2);
    CHECK(recv(program, got, 2 * FRAMES * 2, MSG_WAITALL) == 2 * FRAMES * 2 && abs(got[959] - 2096) <= 1);
    CHECK(set_level(scalar, 0) == 0);
    play(20000, 2);
    CHECK(recv(program, got, 2 * FRAMES * 2, MSG_WAITALL) == 2 * FRAMES * 2 && got[0] > 1900 && got[959] == 0);
    CHECK(set_level(db, 0) == 0 && level(scalar, 0) == 1);
    play(0, 2);
    CHECK(recv(program, got, 2 * FRAMES * 2, MSG_WAITALL) == 2 * FRAMES * 2 && got[959] == 959);
    for (int i = 0; i < 100 && volumes < 2; i++) usleep(10000);
    CHECK(volumes == 2);

    // The samples, more than the ring holds, at some pace, in order and without a gap
    for (int block = 0; block < 50; block += 10) {
        play(block * FRAMES, 10);
        CHECK(recv(program, got + block * FRAMES, 10 * FRAMES * 2, MSG_WAITALL) == 10 * FRAMES * 2);
    }
    for (int i = 0; i < 24000; i++) CHECK(got[i] == (i > 32767 ? 32767 : i));
    // Too loud
    Float32 loud[4] = {3, 3, -3, -3};
    AudioServerPlugInIOCycleInfo cycle = {0};
    (*d)->DoIOOperation(d, 2, 3, 0, kAudioServerPlugInIOOperationWriteMix, 2, &cycle, loud, NULL);
    CHECK(recv(program, got, 4, MSG_WAITALL) == 4 && got[0] == 32767 && got[1] == -32767);
    CHECK((*d)->StopIO(d, 2, 0) == 0 && number(2, kAudioDevicePropertyDeviceIsRunning) == 0);

    // The program dies, plays on without it, and the next one gets none of that
    close(program);
    CHECK(wait_for(2) && size_of(1, kAudioPlugInPropertyDeviceList, any) == 0);
    play(5, 1);
    CHECK((program = connected()) >= 0 && wait_for(3));
    play(9, 1);
    CHECK(recv(program, got, 2, MSG_WAITALL) == 2 && got[0] == 9);
    puts("the sound device: all right");
    return 0;
}
