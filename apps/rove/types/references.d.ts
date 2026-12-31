/// <reference path="../node_modules/@nativescript/types/index.d.ts" />
/// <reference path="../node_modules/@nativescript/types-ios/lib/ios/objc-x86_64/objc!GameController.d.ts" />

/** From the WebRTC framework, which has no typings. */
declare class RTCAudioSessionConfiguration extends NSObject {
  static webRTCConfiguration(): RTCAudioSessionConfiguration;
  static setWebRTCConfiguration(configuration: RTCAudioSessionConfiguration): void;
  categoryOptions: AVAudioSessionCategoryOptions;
}

/** From packages/rove-native. */
declare class RoveBridge extends NSObject {
  static pointerCaptured: boolean;
  static readonly pointerButtons: number;
  static takePointerMovement(): CGPoint;
}

declare namespace Windows.System.Display {
  class DisplayRequest {
    RequestActive(): void;
    RequestRelease(): void;
  }
}

declare namespace Microsoft.UI.Windowing {
  enum AppWindowPresenterKind {
    FullScreen,
    Overlapped,
  }
}

declare function g_set_prgname(name: string): void;

declare const NSWinRT: any;
