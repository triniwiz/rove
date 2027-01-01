#import "RoveBridge.h"
#import <TargetConditionals.h>
#import <UIKit/UIKit.h>
#import <dlfcn.h>
#import <objc/message.h>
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

static BOOL pointerCaptured = NO;
static BOOL typing = NO;

@implementation RoveBridge

+ (BOOL)typing {
  return typing;
}

+ (void)setTyping:(BOOL)value {
  typing = value;
}

+ (NSString *)answer:(NSString *)request {
  char *text = rove_call(request.UTF8String);
  NSString *answer = [NSString stringWithUTF8String:text] ?: @"";
  rove_free(text);
  return answer;
}

+ (void)request:(NSString *)request done:(void (^)(NSString *))done {
  rove_request(request.UTF8String, (void *)CFBridgingRetain([done copy]), RoveDone);
}

+ (BOOL)pointerCaptured {
  return pointerCaptured;
}

#if TARGET_OS_MACCATALYST

/// Catalyst's headers leave these out.
static void *RoveMacFunction(const char *name) {
  return dlsym(RTLD_DEFAULT, name);
}

+ (void)setPointerCaptured:(BOOL)captured {
  if (captured == pointerCaptured) {
    return;
  }
  pointerCaptured = captured;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    [NSNotificationCenter.defaultCenter addObserverForName:@"NSApplicationDidResignActiveNotification"
                                                    object:nil
                                                     queue:nil
                                                usingBlock:^(__unused NSNotification *note) {
                                                  RoveBridge.pointerCaptured = NO;
                                                }];
  });
  int32_t (*associate)(uint32_t) = RoveMacFunction("CGAssociateMouseAndMouseCursorPosition");
  if (associate) {
    associate(!captured);
  }
  Class cursor = NSClassFromString(@"NSCursor");
  ((void (*)(Class, SEL))objc_msgSend)(cursor, NSSelectorFromString(captured ? @"hide" : @"unhide"));
  [self takePointerMovement];
}

+ (CGPoint)takePointerMovement {
  static void (*movement)(int32_t *, int32_t *);
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    movement = RoveMacFunction("CGGetLastMouseDelta");
  });
  int32_t x = 0, y = 0;
  if (movement) {
    movement(&x, &y);
  }
  return CGPointMake(x, y);
}

+ (NSInteger)pointerButtons {
  static bool (*isDown)(int32_t, uint32_t);
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    isDown = RoveMacFunction("CGEventSourceButtonState");
  });
  NSInteger buttons = 0;
  for (uint32_t i = 0; isDown && i < 3; i++) {
    buttons |= isDown(0, i) ? 1 << i : 0;
  }
  return buttons;
}

#else

+ (void)setPointerCaptured:(__unused BOOL)captured {
}

+ (CGPoint)takePointerMovement {
  return CGPointZero;
}

+ (NSInteger)pointerButtons {
  return 0;
}

#endif

@end

#if TARGET_OS_MACCATALYST
static void RoveEndPresses(UIWindow *window, SEL command, NSSet *presses, UIEvent *event) {
  if (RoveBridge.typing) {
    struct objc_super above = {window, class_getSuperclass(UIWindow.class)};
    ((void (*)(struct objc_super *, SEL, NSSet *, UIEvent *))objc_msgSendSuper)(&above, command, presses, event);
  }
}

/// Macs beep for keys that nothing takes, and the keyboard is polled. Windows get them last.
__attribute__((constructor)) static void RoveSilenceKeys(void) {
  class_addMethod(UIWindow.class, @selector(pressesBegan:withEvent:), (IMP)RoveEndPresses, "v@:@@");
}
#endif
