export interface AppWindow {
  setWindowKeepScreenOn(on: boolean): Promise<void>;
  setWindowSystemBarEnable(names: ('status' | 'navigation')[]): Promise<void>;
}

export const appWindow = (): AppWindow | null => null;
