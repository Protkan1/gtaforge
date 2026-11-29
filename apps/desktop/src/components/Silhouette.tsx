import { motion } from "motion/react";
import type { BodyShape } from "@/lib/vehicleShape";

interface Body {
  path: string;
  wheels: [number, number, number][];
  light: [number, number];
}

// Side views facing right, viewBox 200 x 80, ground at y = 62.
const BODIES: Record<BodyShape, Body> = {
  sport: {
    path: "M10 56 L18 46 Q60 40 82 31 Q100 25 128 26 Q152 30 172 42 Q188 46 192 53 L192 58 L10 58 Z",
    wheels: [
      [50, 57, 11],
      [158, 57, 11],
    ],
    light: [186, 48],
  },
  sedan: {
    path: "M8 56 L10 46 Q30 42 50 40 L68 27 Q78 22 120 22 Q137 22 147 38 Q178 40 190 46 L192 58 L8 58 Z",
    wheels: [
      [48, 57, 12],
      [160, 57, 12],
    ],
    light: [187, 47],
  },
  suv: {
    path: "M8 57 L8 40 Q10 34 30 32 L50 17 Q56 13 120 13 Q132 13 145 30 Q182 32 190 40 L192 57 Z",
    wheels: [
      [50, 56, 14],
      [158, 56, 14],
    ],
    light: [187, 41],
  },
  van: {
    path: "M8 57 L8 16 Q8 10 16 10 L140 10 Q150 10 160 26 L180 36 Q190 38 192 46 L192 57 Z",
    wheels: [
      [46, 57, 12],
      [162, 57, 12],
    ],
    light: [188, 44],
  },
  moto: {
    path: "M58 46 L84 32 L118 31 L136 22 L146 25 L134 42 L104 48 Z M90 30 L104 18 L114 20 L106 31 Z",
    wheels: [
      [56, 54, 15],
      [146, 54, 15],
    ],
    light: [142, 25],
  },
};

/**
 * A simple vehicle silhouette. The headlight flashes once when shown and
 * glows softly while the parent card (`group`) is hovered.
 */
export function Silhouette({
  shape,
  ink,
  className,
}: {
  shape: BodyShape;
  ink: string;
  className?: string;
}) {
  const b = BODIES[shape];
  return (
    <svg viewBox="0 0 200 80" className={className} aria-hidden data-shape={shape}>
      <ellipse cx="100" cy="68" rx="92" ry="4" fill="black" opacity="0.25" />
      <path d={b.path} fill={ink} />
      {b.wheels.map(([x, y, r]) => (
        <g key={x}>
          <circle cx={x} cy={y} r={r} fill="#14161b" />
          <circle cx={x} cy={y} r={r * 0.45} fill="#3a3f4a" />
        </g>
      ))}
      {/* beam glow: only while hovered */}
      <ellipse
        cx={b.light[0] + 6}
        cy={b.light[1] + 1}
        rx="14"
        ry="6"
        fill="#fff3d6"
        style={{ filter: "blur(3px)" }}
        className="opacity-0 transition-opacity duration-150 group-hover:opacity-40"
      />
      <ellipse
        cx={b.light[0]}
        cy={b.light[1]}
        rx="4.5"
        ry="2.6"
        fill="#fff3d6"
        className="opacity-50 transition-opacity duration-150 group-hover:opacity-100"
      />
      {/* one flash when the card first appears */}
      <motion.ellipse
        cx={b.light[0]}
        cy={b.light[1]}
        rx="6"
        ry="3.4"
        fill="#ffffff"
        initial={{ opacity: 0 }}
        whileInView={{ opacity: [0, 1, 0] }}
        viewport={{ once: true }}
        transition={{ duration: 0.3, delay: 0.1 }}
      />
    </svg>
  );
}
