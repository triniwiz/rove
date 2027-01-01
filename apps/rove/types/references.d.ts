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
  static typing: boolean;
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
declare function g_bus_get_sync(type: number, cancellable: null, error: null): any;
declare function g_dbus_connection_call_sync(
  connection: any,
  name: string,
  path: string,
  interfaceName: string,
  method: string,
  parameters: any,
  replyType: null,
  flags: number,
  timeoutMs: number,
  cancellable: null,
  error: null,
): any;
declare function g_variant_parse(type: null, text: string, limit: null, end: null, error: null): any;
declare function g_variant_unref(value: any): void;
declare function webkit_web_view_new(): any;
declare function g_object_unref(object: any): void;
declare function g_get_user_runtime_dir(): string;
declare function g_mkdir_with_parents(folder: string, mode: number): number;
declare function g_app_info_create_from_commandline(command: string, name: string, flags: number, error: null): any;
declare function g_app_info_set_as_default_for_type(app: any, type: string, error: null): number;
declare function g_app_info_reset_type_associations(type: string): void;
declare function g_app_info_delete(app: any): number;
declare function g_signal_connect_data(object: any, signal: string, callback: any, data: null, destroyData: null, flags: number): number;
declare function gtk_event_controller_key_new(): any;
declare function gtk_event_controller_set_propagation_phase(controller: any, phase: number): void;
declare function gtk_widget_add_controller(widget: any, controller: any): void;
declare function gtk_window_fullscreen(window: any): void;
declare function gtk_window_unfullscreen(window: any): void;

declare const NSWinRT: any;
