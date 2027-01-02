export interface Console {
  serverId: string;
  deviceName: string;
  consoleType: string;
  powerState: string;
  paired?: boolean;
}

export interface Game {
  id: string;
  name: string;
  kind: 'game' | 'app';
  lastPlayed: string | null;
  /** The address of a square picture. */
  image: string | null;
}

export interface Friend {
  id: string;
  gamertag: string;
  online: boolean;
  favorite: boolean;
  /** Such as the game they play, or when they were last seen. */
  activity: string;
  /** The address of a square picture. */
  image: string | null;
}

export type StreamEvent =
  | { type: 'videoSize'; width: number; height: number }
  | {
      type: 'rumble';
      gamepad: number;
      lowFrequency: number;
      highFrequency: number;
      leftTrigger: number;
      rightTrigger: number;
      durationMs: number;
    }
  | { type: 'stats'; lost: number }
  | { type: 'ended'; message: string; turnedOff?: boolean };

/** What to send on which data channel, in order. */
export interface Talk {
  send: { channel: string; text?: string; bytes?: number[] }[];
  event: StreamEvent | null;
}

export interface Pad {
  index: number;
  /** Values from 0 to 1, in the Gamepad API's standard order. */
  buttons: number[];
  axes: number[];
}

export class RoveError extends Error {
  readonly signedOut: boolean;
  readonly pinWanted: boolean;
  readonly onlineEnded: boolean;
}

/** Quick calls, answered at once. */
export interface Calls {
  /** `services` points at `fake-xbox` instead of Microsoft's servers, for development. */
  init(p: { dataDir: string; services?: string }): {
    signedIn: boolean;
    playStation: { ready: boolean; signedIn: boolean; onlineReady: boolean; online: boolean };
  };
  cancelSignIn(): null;
  signOut(): null;
  signOutPlayStation(): null;
  signOutPlayStationOnline(): null;
  channels(): { label: string; protocol: string }[];
  opened(p: { session: string; channel: string }): Talk;
  received(p: { session: string; channel: string; text?: string; bytes?: number[] }): Talk;
  gamepad(p: { session: string; pad: Pad }): Talk;
  gamepadRemoved(p: { session: string; index: number }): Talk;
  close(p: { session: string }): null;
}

/** Slow requests, answered later. */
export interface Requests {
  startSignIn(): { userCode: string; verificationUri: string };
  finishSignIn(): { signedIn: true };
  consoles(): Console[];
  playStations(): Console[];
  startPlayStationSignIn(): { page: string; redirect: string };
  finishPlayStationSignIn(p: { address: string }): { signedIn: true };
  pairPlayStation(p: { console: string; code: string }): null;
  forgetPlayStation(p: { console: string }): null;
  startPlayStationOnline(): { page: string; redirect: string };
  finishPlayStationOnline(p: { address: string }): { signedIn: true };
  playStationFriends(): Friend[];
  playStationArt(p: { console: string }): Game[];
  /** Games first, the last played ones before the others. */
  games(p: { console: string; fresh?: boolean }): Game[];
  /** Those who are online first, and favorites before the others. */
  friends(): Friend[];
  /** Starts a game on a console that is on. */
  launch(p: { console: string; game: string }): null;
  /** Fills in the text box that is open on the console. */
  typeText(p: { console: string; text: string }): null;
  turnOff(p: { console: string }): null;
  /** `smallPicture` asks for 720p instead of 1440p. */
  open(p: {
    session: string;
    console: string;
    width: number;
    height: number;
    smallPicture?: boolean;
    maxKbps?: number | null;
    pin?: string;
    h265?: boolean;
  }): { stunServer: string | null; channels: { label: string; protocol: string }[] };
  exchange(p: { session: string; sdp: string; candidates: string[] }): { sdp: string; candidates: string[] };
}

export function call<M extends keyof Calls>(method: M, ...params: Parameters<Calls[M]>): ReturnType<Calls[M]>;
export function request<M extends keyof Requests>(
  method: M,
  ...params: Parameters<Requests[M]>
): Promise<ReturnType<Requests[M]>>;
