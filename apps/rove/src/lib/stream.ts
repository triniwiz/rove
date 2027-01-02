import { ref, shallowRef, watch } from 'nativescript-vue';
import { mediaDevices, MediaStream, RTCPeerConnection, RTCRtpReceiver } from '@triniwiz/nativescript-webrtc';
import type { RTCDataChannel } from '@triniwiz/nativescript-webrtc';
import { call, request, RoveError, type Console, type Talk } from '@rove/native';
import { describe } from './account';
import { rumble, stopRumble, watchGamepads, type GamepadHandlers, type GamepadWatch } from './gamepads';
import { QUALITIES, settings } from './settings';
import { keepAwake, preparePlayback } from './device';
import { isPlayStation } from './playstation';

const SIZE = { width: 1920, height: 1080 };
const CONNECT_TIMEOUT_MS = 30_000;
/** Enough for local addresses and one STUN answer. */
const GATHERING_TIMEOUT_MS = 2_000;
/** A picture takes at least one packet, and there are 30 or more a second. */
const MIN_PACKETS_PER_SECOND = 10;
/** H.264 Main, Constrained Baseline, Baseline: best first. */
const PROFILES = ['4d', '42e', '420'];

export type StreamState = 'waking' | 'connecting' | 'streaming' | 'reconnecting' | 'ended';

export interface Stats {
  fps: number;
  mbps: number;
  size: string;
  bufferMs: number;
  roundTripMs: number | null;
  lost: number;
  /** Seconds without a picture from the console. */
  stalledFor: number;
}

let sessions = 0;

/** How long a console may be gone before starting over. Short drops mend by themselves. */
const RESTART_AFTER_MS = 20_000;
/** How long to keep starting over. */
const GIVE_UP_AFTER_MS = 180_000;
const RESTART_PAUSE_MS = 2_000;
const SHORT_STREAM_MS = 120_000;
const MAX_SHORT_STREAMS = 3;

type MenuHandlers = Pick<GamepadHandlers, 'onMenu' | 'isPaused'>;

/** One stream at a time, started over when the console was gone for too long. */
export function useStream(console_: Console, menu: MenuHandlers) {
  const state = ref<StreamState>('waking');
  const error = ref('');
  const pin = ref('');
  const pinWanted = ref(false);
  const media = shallowRef<MediaStream | null>(null);
  const stats = ref<Stats | null>(null);
  const muted = ref(false);
  /** Whether the microphone is heard, or `null` without one. */
  const talking = ref<boolean | null>(null);
  let sound: Sound | null = null;

  function adjustSound() {
    if (sound?.remote) {
      sound.remote.volume = muted.value ? 0 : settings.volume;
    }
    if (sound?.microphone) {
      sound.microphone.enabled = talking.value !== false;
    }
  }
  const stopSound = watch([muted, talking, () => settings.volume], adjustSound);

  let attempt: Attempt | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** When the console was lost, until it's back. */
  let lostAt = 0;
  let streamingSince = 0;
  let shortStreams = 0;
  let stopped = false;

  function start() {
    clearTimeout(timer);
    stopped = false;
    error.value = '';
    pinWanted.value = false;
    stats.value = null;
    if (!lostAt) {
      state.value = 'waking';
    }
    const current: Attempt = startAttempt(console_, pin.value, menu, {
      onState(next) {
        if (current !== attempt) {
          return;
        }
        if (next === 'streaming') {
          lostAt = 0;
          streamingSince ||= Date.now();
          clearTimeout(timer);
        } else if (next === 'reconnecting') {
          lostAt = Date.now();
          timer = setTimeout(() => restart(), RESTART_AFTER_MS);
        } else if (lostAt) {
          return;
        }
        state.value = next;
      },
      onSound(value) {
        if (current === attempt) {
          sound = value;
          talking.value = value.microphone ? (talking.value ?? true) : null;
          adjustSound();
        }
      },
      onMedia: (stream) => current === attempt && (media.value = stream),
      onStats: (value) => current === attempt && (stats.value = value),
      onEnd(message, canRetry, wantsPin) {
        if (current !== attempt) {
          return;
        }
        pinWanted.value = wantsPin;
        if (canRetry && (lostAt || state.value === 'streaming')) {
          restart(message);
        } else {
          finish(message);
        }
      },
    });
    attempt = current;
  }

  function restart(message = "Couldn't reach the console again") {
    clearTimeout(timer);
    lostAt ||= Date.now();
    drop();
    if (streamingSince) {
      shortStreams = lostAt - streamingSince < SHORT_STREAM_MS ? shortStreams + 1 : 0;
      streamingSince = 0;
    }
    if (shortStreams >= MAX_SHORT_STREAMS) {
      finish('The console keeps ending the stream soon after it starts');
      return;
    }
    if (Date.now() - lostAt > GIVE_UP_AFTER_MS) {
      finish(message);
      return;
    }
    console.log(`stream: starting over (${message})`);
    state.value = 'reconnecting';
    timer = setTimeout(start, RESTART_PAUSE_MS);
  }

  function drop() {
    const old = attempt;
    attempt = null;
    old?.stop();
  }

  function finish(message = '') {
    if (stopped) {
      return;
    }
    stopped = true;
    lostAt = 0;
    streamingSince = 0;
    shortStreams = 0;
    clearTimeout(timer);
    drop();
    media.value = null;
    error.value = message;
    state.value = 'ended';
  }

  start();
  return {
    state,
    error,
    media,
    stats,
    muted,
    talking,
    pin,
    pinWanted,
    press: (button: number) => attempt?.press(button),
    retry: start,
    stop() {
      stopSound();
      finish();
    },
  };
}

interface Attempt {
  press(button: number): void;
  stop(): void;
}

interface Sound {
  remote: { volume: number } | null;
  microphone: { enabled: boolean } | null;
}

interface AttemptHandlers {
  onSound(sound: Sound): void;
  onState(state: StreamState): void;
  onMedia(media: MediaStream): void;
  onStats(stats: Stats): void;
  onEnd(message: string, canRetry: boolean, pinWanted: boolean): void;
}

function startAttempt(console_: Console, pin: string, menu: MenuHandlers, handlers: AttemptHandlers): Attempt {
  const session = `stream-${++sessions}`;
  const channels = new Map<string, RTCDataChannel>();
  const cleanups: (() => void)[] = [];
  let state: StreamState = 'waking';
  let pc: RTCPeerConnection | null = null;
  let gamepads: GamepadWatch | null = null;
  let ended = false;
  let lost: number | null = null;

  function report(stats: Stats) {
    handlers.onStats(lost === null ? stats : { ...stats, lost, roundTripMs: null });
  }

  function setState(next: StreamState) {
    state = next;
    handlers.onState(next);
  }

  /** Sends what the Rust core wants to say, and does what the console asked. */
  function talk({ send, event }: Talk) {
    for (const { channel, text, bytes } of send) {
      const target = channels.get(channel);
      if (target?.readyState === 'open') {
        target.send(text ?? new Uint8Array(bytes!));
      }
    }
    if (event?.type === 'rumble') {
      rumble(event);
    } else if (event?.type === 'stats') {
      lost = event.lost;
    } else if (event?.type === 'ended') {
      end(new Error(event.message), !event.turnedOff);
    }
  }

  function stop() {
    if (ended) {
      return;
    }
    ended = true;
    cleanups.forEach((clean) => clean());
    pc?.close();
    call('close', { session });
  }

  function end(e: unknown, canRetry = true) {
    if (ended) {
      return;
    }
    const message = describe(e);
    console.log(`stream: ended ${message}`);
    stop();
    handlers.onEnd(message, canRetry && !(e instanceof RoveError && e.signedOut), e instanceof RoveError && e.pinWanted);
  }

  async function connect() {
    const { smallPicture, maxKbps } = QUALITIES[settings.quality];
    const h265 = __APPLE__ && isPlayStation(console_) && codecsOf('video/h265').length > 0;
    const { stunServer, channels: wanted } = await request('open', {
      session,
      console: console_.serverId,
      ...SIZE,
      smallPicture,
      maxKbps,
      pin: pin || undefined,
      h265,
    });
    if (ended) {
      return;
    }
    setState('connecting');
    preparePlayback();

    const connection = (pc = new RTCPeerConnection({
      iceServers: stunServer ? [{ urls: `stun:${stunServer}` }] : [],
    }));
    const stream = new MediaStream();
    const microphone = settings.microphone ? await openMicrophone() : null;
    if (microphone) {
      cleanups.push(() => microphone.stop());
    }
    if (ended) {
      cleanups.forEach((clean) => clean());
      connection.close();
      return;
    }
    connection.ontrack = ({ track }) => {
      stream.addTrack(track);
      if (track.kind === 'video') {
        handlers.onMedia(stream);
      } else {
        handlers.onSound({ remote: track as any, microphone });
      }
    };
    connection.addTransceiver(microphone ?? 'audio', { direction: microphone ? 'sendrecv' : 'recvonly' });
    preferCodec(connection.addTransceiver('video', { direction: 'recvonly' }), h265 ? 'video/h265' : 'video/h264');

    for (const { label, protocol } of wanted) {
      const channel = connection.createDataChannel(label, { ordered: true, protocol });
      channels.set(label, channel);
      channel.onopen = () => !ended && talk(call('opened', { session, channel: label }));
      channel.onmessage = ({ data }) => {
        if (ended) {
          return;
        }
        const body = typeof data === 'string' ? { text: data } : { bytes: Array.from(new Uint8Array(data)) };
        talk(call('received', { session, channel: label, ...body }));
      };
    }

    const candidates: string[] = [];
    const gathered = new Promise<void>((resolve) => {
      connection.onicecandidate = ({ candidate }) => {
        if (candidate?.candidate) {
          candidates.push(candidate.candidate);
        } else {
          resolve();
        }
      };
      setTimeout(resolve, GATHERING_TIMEOUT_MS);
    });
    const connected = watchConnection(connection);

    await connection.setLocalDescription(await connection.createOffer());
    await gathered;
    const answer = await request('exchange', {
      session,
      sdp: withoutPlayoutDelay(connection.localDescription!.sdp!),
      candidates,
    });
    if (ended) {
      return;
    }
    await connection.setRemoteDescription({ type: 'answer', sdp: answer.sdp });
    for (const candidate of answer.candidates) {
      await connection.addIceCandidate({ candidate, sdpMid: '0', sdpMLineIndex: 0 });
    }
    await connected;
    if (ended) {
      return;
    }

    setState('streaming');
    gamepads = watchGamepads({
      onState: (pad) => talk(call('gamepad', { session, pad })),
      onRemoved: (index) => talk(call('gamepadRemoved', { session, index })),
      ...menu,
    });
    cleanups.push(keepAwake(), stopRumble, watchStats(connection, report), gamepads.stop);
  }

  /** Resolves once connected, and from then on follows the connection. */
  function watchConnection(connection: RTCPeerConnection) {
    return new Promise<void>((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error("Couldn't reach the console")), CONNECT_TIMEOUT_MS);
      cleanups.push(() => clearTimeout(timer));
      connection.oniceconnectionstatechange = () => console.log(`stream: ice ${connection.iceConnectionState}`);
      connection.onconnectionstatechange = () => {
        console.log(`stream: ${connection.connectionState}`);
        switch (connection.connectionState) {
          case 'connected':
            clearTimeout(timer);
            if (state === 'reconnecting') {
              setState('streaming');
            }
            resolve();
            break;
          case 'disconnected':
            if (state === 'streaming') {
              setState('reconnecting');
            }
            break;
          case 'failed':
            reject(new Error("Couldn't reach the console"));
            if (state !== 'connecting') {
              end(new Error('The connection to the console was lost'));
            }
            break;
        }
      };
    });
  }

  connect().catch((e) => end(e));

  return { press: (button) => gamepads?.press(button), stop };
}

/** `null` when it isn't allowed, and the stream goes on without it. */
async function openMicrophone() {
  try {
    const stream = await mediaDevices.getUserMedia({ audio: true });
    return stream.getAudioTracks()[0] ?? null;
  } catch (e) {
    console.log(`stream: no microphone (${e})`);
    return null;
  }
}

const videoCodecs = () => RTCRtpReceiver.getCapabilities('video')?.codecs ?? [];
const codecsOf = (type: string) => videoCodecs().filter((c) => c.mimeType.toLowerCase() === type);

function preferCodec(transceiver: ReturnType<RTCPeerConnection['addTransceiver']>, type: string) {
  const rank = (c: { sdpFmtpLine?: string }) => {
    const profile = /profile-level-id=(\w+)/i.exec(c.sdpFmtpLine ?? '')?.[1].toLowerCase() ?? '';
    const i = PROFILES.findIndex((p) => profile.startsWith(p));
    return i < 0 ? PROFILES.length : i;
  };
  const wanted = codecsOf(type).sort((a, b) => rank(a) - rank(b));
  if (!wanted.length) {
    throw new Error("This device can't play H.264 video");
  }
  // Resends and error correction are listed as codecs too.
  const repair = videoCodecs().filter((c) => /\/(rtx|red|ulpfec|flexfec-03)$/i.test(c.mimeType));
  transceiver.setCodecPreferences([...wanted, ...repair]);
}

/**
 * Consoles ask for no playout delay, and WebRTC then gives pictures no time to be shown at. When one has
 * a time all the same, often the first, it takes every later one for late and drops it. Not offering the
 * extension avoids that.
 */
function withoutPlayoutDelay(sdp: string) {
  return sdp.replace(/a=extmap:.*playout-delay\r\n/g, '');
}

function watchStats(pc: RTCPeerConnection, report: (stats: Stats) => void) {
  let last: any = null;
  let lastPair: any = null;
  let stalledFor = 0;
  const timer = setInterval(async () => {
    let video: any;
    let pair: any;
    (await pc.getStats()).forEach((s: any) => {
      if (s.type === 'inbound-rtp' && s.kind === 'video') {
        video = s;
      } else if (s.type === 'candidate-pair' && s.nominated && s.state === 'succeeded') {
        pair = s;
      }
    });
    if (!video) {
      return;
    }
    if (last) {
      const seconds = (video.timestamp - last.timestamp) / 1000 || 1;
      const packets = video.packetsReceived - last.packetsReceived;
      const stalled = packets / seconds < MIN_PACKETS_PER_SECOND;
      if (stalled || stalledFor) {
        const change = (name: string) => (pair?.[name] ?? 0) - (lastPair?.[name] ?? 0);
        console.log(
          `stream: ${stalled ? 'stalled' : 'resumed'} packets=${packets} total=${video.packetsReceived} bytes=${video.bytesReceived}` +
            ` lost=${video.packetsLost} nack=${video.nackCount} pli=${video.pliCount} keyframes=${video.keyFramesDecoded}` +
            ` dropped=${video.framesDropped} pair=${pair?.id} switched=${pair?.id !== lastPair?.id}` +
            ` rtt=${pair?.currentRoundTripTime} answers=${change('responsesReceived')} asked=${change('requestsReceived')}` +
            ` in=${change('bytesReceived')} out=${change('bytesSent')}`,
        );
      }
      stalledFor = stalled ? stalledFor + seconds : 0;
      const emitted = video.jitterBufferEmittedCount - last.jitterBufferEmittedCount;
      report({
        fps: Math.round((video.framesDecoded - last.framesDecoded) / seconds),
        mbps: ((video.bytesReceived - last.bytesReceived) * 8) / seconds / 1e6,
        size: `${video.frameWidth ?? 0}×${video.frameHeight ?? 0}`,
        bufferMs: emitted ? ((video.jitterBufferDelay - last.jitterBufferDelay) / emitted) * 1000 : 0,
        roundTripMs: pair?.currentRoundTripTime != null ? pair.currentRoundTripTime * 1000 : null,
        // Late packets count as found again, sometimes twice.
        lost: Math.max(0, video.packetsLost ?? 0),
        stalledFor,
      });
    }
    last = video;
    lastPair = pair;
  }, 1000);
  return () => clearInterval(timer);
}
