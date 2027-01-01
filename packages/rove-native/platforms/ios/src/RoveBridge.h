#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

@interface RoveBridge : NSObject

/// Not named `call`: that is Function.prototype.call in JavaScript, on Android too.
+ (NSString *)answer:(NSString *)request;

/// Calls `done` once, on the main thread.
+ (void)request:(NSString *)request done:(void (^)(NSString *answer))done;

/// Hides the pointer and keeps it in place, so that the mouse can turn a camera. Only on a Mac. It ends
/// by itself when another app comes to the front.
@property(class, nonatomic) BOOL pointerCaptured;
@property(class, nonatomic) BOOL typing;

/// How far the mouse was moved since the last call.
+ (CGPoint)takePointerMovement;

/// 1 for the left button, 2 for the right one and 4 for the middle one, added up.
@property(class, nonatomic, readonly) NSInteger pointerButtons;

@end

NS_ASSUME_NONNULL_END
