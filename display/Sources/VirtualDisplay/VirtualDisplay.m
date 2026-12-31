#import "VirtualDisplay.h"

// CoreGraphics has these classes, but Apple gives no header for them and may change them. The declarations are what the
// Objective-C runtime tells of them on macOS 26, as far as they are used here.
@interface CGVirtualDisplayMode : NSObject
- (instancetype)initWithWidth:(unsigned)width height:(unsigned)height refreshRate:(double)rate;
@end
@interface CGVirtualDisplaySettings : NSObject
@property(nonatomic, retain) NSArray<CGVirtualDisplayMode *> *modes;
@property(nonatomic) unsigned hiDPI;
@end
@interface CGVirtualDisplayDescriptor : NSObject
@property(nonatomic, retain) dispatch_queue_t queue;
@property(nonatomic, retain) NSString *name;
@property(nonatomic) unsigned vendorID, productID, serialNum, maxPixelsWide, maxPixelsHigh;
@property(nonatomic) CGSize sizeInMillimeters;
@end
@interface CGVirtualDisplay : NSObject
@property(nonatomic, readonly) CGDirectDisplayID displayID;
- (nullable instancetype)initWithDescriptor:(CGVirtualDisplayDescriptor *)descriptor;
- (BOOL)applySettings:(CGVirtualDisplaySettings *)settings;
@end

@implementation VirtualDisplay {
    CGVirtualDisplay *_display;
}
- (nullable instancetype)initWithName:(NSString *)name width:(unsigned)width height:(unsigned)height {
    if (!(self = [super init])) return nil;
    // By name: a macOS without them gives nil, and does not refuse to start the program
    CGVirtualDisplayDescriptor *d = [NSClassFromString(@"CGVirtualDisplayDescriptor") new];
    d.queue = dispatch_get_main_queue();
    d.name = name;
    // Always the same, so that macOS remembers where the user has placed the display
    d.vendorID = 0x1209;
    d.productID = 0x92;
    d.serialNum = 1;
    d.maxPixelsWide = width;
    d.maxPixelsHigh = height;
    d.sizeInMillimeters = CGSizeMake(400, 400.0 * height / width);
    _display = [[NSClassFromString(@"CGVirtualDisplay") alloc] initWithDescriptor:d];
    CGVirtualDisplaySettings *s = [NSClassFromString(@"CGVirtualDisplaySettings") new];
    s.hiDPI = 0;
    CGVirtualDisplayMode *mode = [[NSClassFromString(@"CGVirtualDisplayMode") alloc] initWithWidth:width
                                                                                           height:height
                                                                                      refreshRate:60];
    if (!_display || !mode) return nil;
    s.modes = @[ mode ];
    return [_display applySettings:s] ? self : nil;
}
- (CGDirectDisplayID)displayID {
    return _display.displayID;
}
@end
