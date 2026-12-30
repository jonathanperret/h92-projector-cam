#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

/// A display that macOS believes to be there. It goes when this object does, or the program ends.
@interface VirtualDisplay : NSObject
@property(readonly) CGDirectDisplayID displayID;
/// One mode only, `width` x `height`. Nil if this macOS refuses.
- (nullable instancetype)initWithName:(NSString *)name width:(unsigned)width height:(unsigned)height;
- (instancetype)init NS_UNAVAILABLE;
@end

NS_ASSUME_NONNULL_END
