import { type CSSProperties, forwardRef, useEffect, useImperativeHandle, useRef } from "react";
import type { Figure } from "./figure";
import { Stage, type StageOptions } from "./stage";

export interface MilanimaProps extends StageOptions {
  /** The figure's `.mila` file. */
  src: string;
  /** The `.mila` file of a room for it to stand in. */
  room?: string;
  /** Which of the room's views to show, or of the figure's if there is no room. */
  view?: string;
  /** What there is to see, for people who cannot see it. */
  label: string;
  className?: string;
  style?: CSSProperties;
  onReady?: (figure: Figure, stage: Stage) => void;
  /** Called if there is nothing to show: no WebGL2, or a file that did not load. */
  onTrouble?: (error: Error) => void;
}

export interface MilanimaHandle {
  /** Plays a gesture. False if it was cut short, could not begin, or nothing has loaded yet. */
  play(name: string): Promise<boolean>;
  readonly figure: Figure | null;
  readonly stage: Stage | null;
}

/** A figure on a page made with React 18 or later. It fills the box it is given. */
export const Milanima = forwardRef<MilanimaHandle, MilanimaProps>(function Milanima(props, ref) {
  const { src, room, view, label, className, style, wasm, still, follow, sharpness } = props;
  const box = useRef<HTMLDivElement>(null);
  const live = useRef<{ stage: Stage | null; figure: Figure | null }>({ stage: null, figure: null });
  // The newest callbacks, without starting again when only they change.
  const latest = useRef(props);
  latest.current = props;
  const background = JSON.stringify(props.background ?? (room ? "light" : "clear"));
  const wasmFile = wasm && String(wasm);

  useImperativeHandle(
    ref,
    () => ({
      play: async (name) => (await live.current.figure?.play(name)) ?? false,
      get figure() {
        return live.current.figure;
      },
      get stage() {
        return live.current.stage;
      },
    }),
    [],
  );

  useEffect(() => {
    // A canvas serves one stage only, so each one gets its own.
    const canvas = document.createElement("canvas");
    canvas.style.cssText = "display:block;width:100%;height:100%";
    box.current!.append(canvas);
    let gone = false;
    let stage: Stage | null = null;
    (async () => {
      const made = await Stage.create(canvas, {
        wasm: wasmFile,
        still,
        follow,
        sharpness,
        background: JSON.parse(background),
      });
      if (gone) return made.close();
      stage = made;
      const place = room ? await made.add(room) : null;
      const position = place?.stand;
      const figure = await made.add(src, position ? { position } : {});
      if (view) made.see(place ?? figure, view);
      live.current = { stage: made, figure };
      latest.current.onReady?.(figure, made);
    })().catch((error: Error) => {
      if (gone) return;
      if (latest.current.onTrouble) latest.current.onTrouble(error);
      else console.error(error);
    });
    return () => {
      gone = true;
      live.current = { stage: null, figure: null };
      stage?.close();
      canvas.remove();
    };
  }, [src, room, view, wasmFile, still, follow, sharpness, background]);

  return <div ref={box} role="img" aria-label={label} className={className} style={style} />;
});
