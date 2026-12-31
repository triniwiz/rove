import { host } from 'ns:arkts';
import type { AppWindow } from './appWindow';

export const appWindow = (): AppWindow | null => host.windowStage?.getMainWindowSync() ?? null;
