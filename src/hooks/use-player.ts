import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";

import type { Source } from "@/lib/engine";

/** In seconds, and shorter than any frame. Seeking to the exact time of a frame can show
 * the previous one, because the time of a frame is rarely a round number. */
const SEEK_MARGIN = 0.001;

/** How long before the end of an extract its stop is scheduled, in seconds. The position is
 * only reported four times per second when no image is drawn. */
const STOP_NOTICE = 0.5;

export type Player = ReturnType<typeof usePlayer>;

/** Plays the source in the `<video>` element that receives `key`, `ref` and `events`. When
 * the file changes, disappears or comes back, the element is replaced and the player starts
 * again. */
export function usePlayer(source: Source, found: boolean) {
  const { duration, frameRate } = source;
  const key = JSON.stringify([source, found]);
  const video = useRef<HTMLVideoElement>(null);
  const [element, setElement] = useState<HTMLVideoElement | null>(null);
  const ref = useCallback((element: HTMLVideoElement | null) => {
    video.current = element;
    setElement(element);
  }, []);
  const [positionStore] = useState(() => createStore(0));
  /** The time of the image on screen, for what is drawn over it. */
  const [frameStore] = useState(() => createStore(0));
  const [status, setStatus] = useState<"loading" | "ready" | "unplayable">(
    "loading",
  );
  const [playing, setPlaying] = useState(false);
  /** Given by the button that started the extract. It is kept during a pause. */
  const [extractId, setExtractId] = useState<string | null>(null);
  const currentExtract = useRef<string | null>(null);
  const extractEnd = useRef<number | null>(null);
  const stopTimer = useRef<number | undefined>(undefined);
  /** Requested while another seek was in progress. Only the last one is kept. */
  const nextSeek = useRef<number | null>(null);
  /** The time of the image on screen. */
  const frameTime = useRef(0);
  /** The position stays the requested one while the player is paused, even between two
   * images. A limit of a clip can then be reached and assigned again without moving. */
  const keepsPosition = useRef(false);

  const leaveExtract = useCallback(() => {
    window.clearTimeout(stopTimer.current);
    extractEnd.current = null;
    currentExtract.current = null;
    setExtractId(null);
  }, []);

  const seek = useCallback(
    (seconds: number, { exact = false } = {}) => {
      const element = video.current;
      if (!element) return;
      const target = Math.min(Math.max(seconds, 0), duration);
      positionStore.set(target);
      // The end of the video has no image of its own: the last one stays on screen.
      keepsPosition.current = exact || target >= duration;
      if (element.seeking) {
        nextSeek.current = target;
      } else {
        element.currentTime = Math.min(target + SEEK_MARGIN, duration);
      }
    },
    [duration, positionStore],
  );

  /** A refusal to play is reported by the `error` event of the element. */
  const play = useCallback(
    () => void video.current?.play().catch(() => {}),
    [],
  );

  const stopAtExtractEnd = useCallback(() => {
    const element = video.current;
    const end = extractEnd.current;
    if (!element || element.paused || end === null) return;
    // Until the start of the extract is reached, the current time means nothing.
    if (element.seeking || nextSeek.current !== null) return;
    window.clearTimeout(stopTimer.current);
    const remaining = end - element.currentTime;
    if (remaining <= SEEK_MARGIN) {
      element.pause();
      leaveExtract();
      seek(end, { exact: true });
    } else if (remaining < STOP_NOTICE) {
      stopTimer.current = window.setTimeout(stopAtExtractEnd, remaining * 1000);
    }
  }, [leaveExtract, seek]);

  // Nothing is kept from the previous file.
  useEffect(
    () => () => {
      leaveExtract();
      nextSeek.current = null;
      frameTime.current = 0;
      keepsPosition.current = false;
      frameStore.set(0);
      positionStore.set(0);
      setPlaying(false);
      setStatus("loading");
    },
    [key, leaveExtract, frameStore, positionStore],
  );

  // While the video plays, the position is the time of the image, as given by the file.
  useEffect(() => {
    if (!element) return;
    let request = 0;
    const onFrame: VideoFrameRequestCallback = (_, { mediaTime }) => {
      frameTime.current = mediaTime;
      frameStore.set(mediaTime);
      const kept = keepsPosition.current && element.paused;
      if (nextSeek.current === null && !kept) {
        positionStore.set(Math.min(mediaTime, duration));
      }
      stopAtExtractEnd();
      request = element.requestVideoFrameCallback(onFrame);
    };
    request = element.requestVideoFrameCallback(onFrame);
    return () => {
      element.cancelVideoFrameCallback(request);
      element.pause();
      window.clearTimeout(stopTimer.current);
    };
  }, [element, duration, frameStore, positionStore, stopAtExtractEnd]);

  const controls = useMemo(
    () => ({
      /** The position to give to a limit of a clip. */
      position: positionStore.get,
      goTo(seconds: number) {
        leaveExtract();
        video.current?.pause();
        seek(seconds, { exact: true });
      },
      /** Does nothing when this extract is not the current one. */
      stopExtract(id: string) {
        if (currentExtract.current !== id) return;
        video.current?.pause();
        leaveExtract();
      },
      /** Moves without interrupting the playback. */
      move(seconds: number) {
        leaveExtract();
        seek(seconds);
      },
      toggle() {
        const element = video.current;
        if (!element) return;
        if (!element.paused) {
          element.pause();
          return;
        }
        if (positionStore.get() >= duration) seek(0);
        play();
      },
      step(direction: 1 | -1) {
        const element = video.current;
        // When a key is held down, the next image waits for the previous one.
        if (!element || element.seeking) return;
        leaveExtract();
        element.pause();
        const frame = 1 / frameRate;
        const target = frameTime.current + direction * frame;
        if (target > duration - frame / 4) {
          seek(duration);
        } else {
          // Aiming at the middle of the image tolerates an irregular frame rate.
          keepsPosition.current = false;
          frameTime.current = Math.max(target, 0);
          positionStore.set(frameTime.current);
          element.currentTime = Math.max(target + frame / 2, 0);
        }
      },
      playExtract(id: string, from: number, to: number) {
        leaveExtract();
        seek(from);
        extractEnd.current = to;
        currentExtract.current = id;
        setExtractId(id);
        play();
      },
    }),
    [duration, frameRate, leaveExtract, play, positionStore, seek],
  );

  const events = {
    onLoadedMetadata() {
      // The web view plays the sound alone when it cannot decode the image.
      const hasImage = (video.current?.videoWidth ?? 0) > 0;
      setStatus(hasImage ? "ready" : "unplayable");
    },
    onError: () => setStatus("unplayable"),
    onPlay: () => setPlaying(true),
    onPause() {
      window.clearTimeout(stopTimer.current);
      setPlaying(false);
    },
    onTimeUpdate: stopAtExtractEnd,
    onSeeked() {
      const target = nextSeek.current;
      nextSeek.current = null;
      if (target !== null) seek(target);
    },
    onEnded() {
      leaveExtract();
      keepsPosition.current = true;
      positionStore.set(duration);
    },
  };

  return {
    key,
    ref,
    duration,
    events,
    status,
    playable: status === "ready",
    playing,
    playingExtractId: playing ? extractId : null,
    positionStore,
    frameStore,
    controls,
  };
}

/** Follows the positionStore, in seconds. It changes with every image, so only small components use it. */
export const usePosition = ({ positionStore }: Player) =>
  useSyncExternalStore(positionStore.subscribe, positionStore.get);

/** Follows what `select` returns for the time of the image on screen and for the position, in
 * seconds. The component is only drawn again when the result changes. */
export function useImage(
  { frameStore, positionStore }: Player,
  select: (frameTime: number, position: number) => number | null,
) {
  const subscribe = useCallback(
    (listener: () => void) => {
      const leaveFrames = frameStore.subscribe(listener);
      const leavePositions = positionStore.subscribe(listener);
      return () => {
        leaveFrames();
        leavePositions();
      };
    },
    [frameStore, positionStore],
  );
  return useSyncExternalStore(subscribe, () =>
    select(frameStore.get(), positionStore.get()),
  );
}

/** Holds a number of seconds, with the precision of the durations given by FFprobe. */
function createStore(value: number) {
  const listeners = new Set<() => void>();
  return {
    get: () => value,
    set(updated: number) {
      value = Math.round(updated * 1e6) / 1e6;
      listeners.forEach((listener) => listener());
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}
