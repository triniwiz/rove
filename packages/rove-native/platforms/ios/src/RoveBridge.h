#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

@interface RoveBridge : NSObject

/// Not named `call`: that is Function.prototype.call in JavaScript, on Android too.
+ (NSString *)answer:(NSString *)request;

/// Calls `done` once, on the main thread.
+ (void)request:(NSString *)request done:(void (^)(NSString *answer))done;

@end

NS_ASSUME_NONNULL_END
