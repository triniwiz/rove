/// <reference path="../node_modules/@nativescript/types/index.d.ts" />
/// <reference path="../node_modules/@nativescript/types-ios/lib/ios/objc-x86_64/objc!GameController.d.ts" />

/** From the WebRTC framework, which has no typings. */
declare class RTCAudioSessionConfiguration extends NSObject {
  static webRTCConfiguration(): RTCAudioSessionConfiguration;
  static setWebRTCConfiguration(configuration: RTCAudioSessionConfiguration): void;
  categoryOptions: AVAudioSessionCategoryOptions;
}
