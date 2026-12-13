import { Volume1, Volume2, VolumeX } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export type AudioLevel = { volume: number; muted: boolean };
export const defaultAudio: AudioLevel = { volume: 35, muted: true };
export type AudioChange = (value: AudioLevel, target?: string) => void;

// Apply the first gesture immediately. Coalesce rapid pointer moves and flush
// the final value on release, including keyboard and accessibility changes.
export function useVolume(onError: (message: string) => void) {
  const [level, display] = useState(defaultAudio);
  const timer = useRef<number | undefined>(undefined);
  const pending = useRef<{ value: AudioLevel; target?: string } | null>(null);
  const request = useRef(0);
  const sending = useRef(false);
  const flush = () => {
    window.clearTimeout(timer.current);
    timer.current = undefined;
    if (!pending.current) return;
    const { value, target } = pending.current;
    pending.current = null;
    const seq = ++request.current;
    sending.current = true;
    invoke("set_audio", { value, target: target ?? null })
      .catch((e) => {
        if (seq === request.current) onError(String(e));
      })
      .finally(() => {
        if (seq === request.current) sending.current = false;
      });
  };
  const change: AudioChange = (value, target) => {
    display(value);
    pending.current = { value, target };
    if (timer.current === undefined) {
      flush();
      timer.current = window.setTimeout(flush, 60);
    }
  };
  useEffect(() => () => flush(), []);
  const sync = (value: AudioLevel) => {
    if (!pending.current && !sending.current) display(value);
  };
  return { level, change, sync, flush };
}
export type AudioControls = ReturnType<typeof useVolume>;
type Props = { audio: AudioControls; target?: string };
export default function VideoVolume({ audio, target }: Props) {
  const { level, change, flush } = audio;
  const { volume } = level;
  const muted = level.muted || volume === 0;
  const Icon = muted ? VolumeX : volume < 50 ? Volume1 : Volume2;
  const label = muted ? "Unmute video" : "Mute video";
  function toggle() {
    change({ volume: volume || defaultAudio.volume, muted: !muted }, target);
    flush();
  }
  return (
    <div
      className={"volume-control" + (muted ? " quiet" : "")}
      role="group"
      aria-label="Video audio"
    >
      <button
        type="button"
        className="speaker"
        aria-label={label}
        title={label}
        onClick={toggle}
      >
        <Icon />
      </button>
      <input
        type="range"
        min="0"
        max="100"
        step="1"
        value={volume}
        aria-label="Video volume"
        aria-valuetext={volume + "%" + (muted ? ", muted" : "")}
        style={{ backgroundSize: volume + "% 4px, 100% 4px" }}
        onChange={(e) => {
          const n = e.currentTarget.valueAsNumber;
          change({ volume: n, muted: n === 0 }, target);
        }}
        onPointerUp={flush}
        onPointerCancel={flush}
        onKeyUp={flush}
        onBlur={flush}
      />
      <span className="volume-value">{volume}%</span>
    </div>
  );
}
