#import "RoveBridge.h"
#import <TargetConditionals.h>
#import <UIKit/UIKit.h>
#import <objc/runtime.h>

// crates/rove-bridge/src/platform.rs
extern char *rove_call(const char *request);
extern void rove_free(char *answer);
extern void rove_request(const char *request, void *context, void (*done)(void *context, const char *answer));

static void RoveDone(void *context, const char *text) {
  void (^done)(NSString *) = CFBridgingRelease(context);
  NSString *answer = [NSString stringWithUTF8String:text] ?: @"";
  dispatch_async(dispatch_get_main_queue(), ^{
    done(answer);
  });
}

@implementation RoveBridge

+ (NSString *)answer:(NSString *)request {
  char *text = rove_call(request.UTF8String);
  NSString *answer = [NSString stringWithUTF8String:text] ?: @"";
  rove_free(text);
  return answer;
}

+ (void)request:(NSString *)request done:(void (^)(NSString *))done {
  rove_request(request.UTF8String, (void *)CFBridgingRetain([done copy]), RoveDone);
}

@end

#if TARGET_OS_MACCATALYST
static void RoveEndPresses(__unused id window, __unused SEL command, __unused NSSet *presses, __unused UIEvent *event) {}

/// Macs beep for keys that nothing takes, and the keyboard is polled. Windows get them last.
__attribute__((constructor)) static void RoveSilenceKeys(void) {
  class_addMethod(UIWindow.class, @selector(pressesBegan:withEvent:), (IMP)RoveEndPresses, "v@:@@");
}
#endif
