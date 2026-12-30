import { TextField } from "@islnd/glass";
import type { HexColor } from "@islnd/ui";
import { useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type PointerEvent } from "react";
import { useTranslation } from "react-i18next";
import { canBeHex, readHex, toHex, toHsv, type Hsv } from "../../icon/hsv";

type Props = {
  color: HexColor;
  /** True when it was just asked for, so it is scrolled into sight. */
  isAskedFor: boolean;
  onChange: (color: HexColor) => void;
};

const arrows: Record<string, [key: "saturation" | "brightness", way: number]> = {
  ArrowLeft: ["saturation", -1],
  ArrowRight: ["saturation", 1],
  ArrowDown: ["brightness", -1],
  ArrowUp: ["brightness", 1],
};

export function CustomColor({ color, isAskedFor, onChange }: Props) {
  const { t } = useTranslation();
  const note = useId();
  const [held, setHeld] = useState(() => toHsv(color));
  const [typed, setTyped] = useState<string | null>(null);
  const [isLeft, setLeft] = useState(false);
  const inputs = { saturation: useRef<HTMLInputElement>(null), brightness: useRef<HTMLInputElement>(null) };
  // Kept beside the color, as black and gray say nothing about the hue.
  const hsv = toHex(held) === color ? held : toHsv(color, held.hue);
  const isInvalid = typed !== null && (isLeft ? !readHex(typed, true) : !canBeHex(typed));
  // A press takes focus from the field and picks a color before React has drawn the field's.
  const latest = useRef(hsv);
  useLayoutEffect(() => {
    latest.current = hsv;
  });
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (isAskedFor) box.current!.scrollIntoView?.({ block: "nearest" });
  }, []);

  function move(more: Partial<Hsv>) {
    const next = { ...latest.current, ...more };
    latest.current = next;
    setHeld(next);
    setTyped(null);
    onChange(toHex(next));
  }

  function take(next: HexColor) {
    latest.current = toHsv(next, latest.current.hue);
    setHeld(latest.current);
    onChange(next);
  }

  function type(text: string) {
    setTyped(text);
    setLeft(false);
    const next = readHex(text);
    if (next) take(next);
  }

  /** Says whether the field holds a color. */
  function finish() {
    if (typed === null) return true;
    const next = readHex(typed, true);
    setLeft(true);
    if (!next) return false;
    take(next);
    setTyped(null);
    return true;
  }

  function onArrow(event: KeyboardEvent) {
    const arrow = arrows[event.key];
    if (!arrow || event.metaKey || event.ctrlKey || event.altKey) return;
    event.preventDefault();
    const [key, way] = arrow;
    const percent = Math.round(latest.current[key] * 100) + way * (event.shiftKey ? 10 : 1);
    inputs[key].current!.focus();
    move({ [key]: Math.min(100, Math.max(0, percent)) / 100 });
  }

  function point(event: PointerEvent<HTMLElement>) {
    const box = event.currentTarget.getBoundingClientRect();
    const share = (value: number) => Math.min(1, Math.max(0, value || 0));
    move({
      saturation: share((event.clientX - box.left) / box.width),
      brightness: share(1 - (event.clientY - box.top) / box.height),
    });
  }

  const percent = (key: "saturation" | "brightness") => {
    const value = Math.round(hsv[key] * 100);
    return (
      <input
        ref={inputs[key]}
        type="range"
        className="for-screen-readers"
        tabIndex={0}
        min={0}
        max={100}
        aria-label={t(`customColor.${key}`)}
        aria-valuetext={`${value}%`}
        value={value}
        onChange={(event) => move({ [key]: Number(event.target.value) / 100 })}
        onKeyDown={onArrow}
      />
    );
  };
  const hue = Math.round(hsv.hue) % 360;
  const places = {
    "--hue": toHex({ hue: hsv.hue, saturation: 1, brightness: 1 }),
    "--chosen": color,
    "--across": `${hsv.saturation * 100}%`,
    "--down": `${(1 - hsv.brightness) * 100}%`,
  } as CSSProperties;

  return (
    <div ref={box} className="custom-color" role="group" aria-label={t("customColor.title")} style={places}>
      <div
        className="color-area"
        onPointerDown={(event) => {
          if (event.button !== 0) return;
          event.preventDefault();
          event.currentTarget.setPointerCapture?.(event.pointerId);
          inputs.saturation.current!.focus();
          point(event);
        }}
        onPointerMove={(event) => {
          if (event.currentTarget.hasPointerCapture?.(event.pointerId)) point(event);
        }}
      >
        {percent("saturation")}
        {percent("brightness")}
        <span className="color-thumb" aria-hidden />
      </div>
      <input
        type="range"
        className="hue"
        tabIndex={0}
        min={0}
        max={359}
        aria-label={t("customColor.hue")}
        aria-valuetext={`${hue}°`}
        value={hue}
        onChange={(event) => move({ hue: Number(event.target.value) })}
      />
      <TextField
        aria-label={t("customColor.hex")}
        aria-invalid={isInvalid || undefined}
        aria-describedby={isInvalid ? note : undefined}
        autoComplete="off"
        autoCorrect="off"
        autoCapitalize="off"
        spellCheck={false}
        value={typed ?? color}
        onChange={type}
        onBlur={finish}
        onKeyDown={(event) => {
          // Return goes on to Save, as in the other fields, unless there is no color to save.
          if (event.key === "Enter" && !finish()) event.preventDefault();
        }}
      />
      {isInvalid && (
        <p id={note} className="failure" role="alert">
          {t("customColor.invalid")}
        </p>
      )}
    </div>
  );
}
